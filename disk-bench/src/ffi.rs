use super::*;
use std::{
    cell::UnsafeCell,
    fs::{self, File, OpenOptions},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::*, Memory::*},
};
pub(super) struct WorkDir {
    path: PathBuf,
    raw: Option<Volume>,
}
impl WorkDir {
    pub fn new(v: &Volume, raw: bool) -> Result<Self, Failure> {
        if raw {
            return Ok(Self {
                path: PathBuf::new(),
                raw: Some(v.clone()),
            });
        }
        if !v.guid.starts_with(r"\\?\Volume{") || !v.guid.ends_with(r"}\") {
            return Err(Failure::Changed);
        }
        Self::at(PathBuf::from(&v.guid))
    }
    fn at(root: PathBuf) -> Result<Self, Failure> {
        let path = root.join(format!(
            "USBscape-test-{:016x}",
            rand_core::OsRng.next_u64()
        ));
        fs::create_dir(&path)?;
        Ok(Self { path, raw: None })
    }
    pub fn open(&self, index: usize, len: u64) -> Result<Queue, Failure> {
        let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED;
        let f = if let Some(v) = &self.raw {
            // Physical drives are always opened read-only. Windows enforces elevation.
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(flags)
                .open(format!(r"\\.\PhysicalDrive{}", v.disk))?;
            if !usb_core::volume_info(&v.drive)?.same_medium(v) {
                return Err(Failure::Changed);
            }
            file
        } else {
            let file = OpenOptions::new()
                .create_new(true)
                .share_mode(0)
                .read(true)
                .write(true)
                .custom_flags(flags | FILE_FLAG_WRITE_THROUGH | FILE_FLAG_DELETE_ON_CLOSE)
                .open(self.path.join(format!("{index}.bin")))?;
            file.set_len(len)?;
            file
        };
        Ok(Queue::new(f, self.raw.is_some())?)
    }
}
impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.raw.is_none() {
            let _ = fs::remove_dir(&self.path);
        }
    }
}

struct Buffer(*mut u8);
impl Buffer {
    fn new() -> io::Result<Self> {
        // SAFETY: VirtualAlloc commits one page-aligned MiB; only the owning slot
        // issues I/O and releases it after all completions have been drained.
        let ptr = unsafe {
            VirtualAlloc(
                null_mut(),
                MIB as usize,
                MEM_RESERVE | MEM_COMMIT,
                PAGE_READWRITE,
            )
        };
        if ptr.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(ptr.cast()))
        }
    }
    fn bytes(&mut self, n: u32) -> &mut [u8] {
        assert!(u64::from(n) <= MIB);
        unsafe { std::slice::from_raw_parts_mut(self.0, n as usize) }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            VirtualFree(self.0.cast(), 0, MEM_RELEASE);
        }
    }
}
struct Slot {
    buf: Buffer,
    ov: Box<UnsafeCell<OVERLAPPED>>,
    index: u64,
    pending: bool,
}
pub(super) struct Queue {
    file: File,
    port: OwnedHandle,
    slots: Vec<Slot>,
    raw: bool,
}
impl Queue {
    fn new(file: File, raw: bool) -> io::Result<Self> {
        let port = unsafe { CreateIoCompletionPort(file.as_raw_handle(), null_mut(), 0, 1) };
        if port.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            file,
            port: unsafe { OwnedHandle::from_raw_handle(port) },
            slots: Vec::new(),
            raw,
        })
    }
    fn complete(&mut self) -> Result<(usize, u32), Failure> {
        let (mut n, mut ov) = (0, null_mut());
        let ok = unsafe {
            GetQueuedCompletionStatus(self.port.as_raw_handle(), &mut n, &mut 0, &mut ov, 250)
        };
        let err = io::Error::last_os_error();
        if ov.is_null() {
            return Err(Failure::from(err));
        }
        let i = self
            .slots
            .iter()
            .position(|slot| slot.ov.get() == ov)
            .expect("only this queue posts completions");
        self.slots[i].pending = false;
        if ok == 0 {
            return Err(err.into());
        }
        Ok((i, n))
    }
    pub fn transfer(&mut self, p: Pass, m: &mut Meter<'_>) -> Result<u64, Failure> {
        let Job {
            block,
            queue,
            write,
        } = p.job;
        if write && self.raw {
            return Err(Failure::Unsupported);
        }
        let mut rng = Xoshiro256PlusPlus::from_entropy();
        while self.slots.len() < queue as usize {
            let mut buf = Buffer::new()?;
            rng.fill_bytes(buf.bytes(MIB as _));
            self.slots.push(Slot {
                buf,
                ov: Box::new(UnsafeCell::new(unsafe { std::mem::zeroed() })),
                index: 0,
                pending: false,
            });
        }
        let mut submitted = 0;
        let mut done = 0;
        let mut active = 0;
        let mut last = Instant::now();
        loop {
            m.check()?;
            while active < queue
                && submitted < p.bytes
                && p.deadline.is_none_or(|t| Instant::now() < t)
            {
                let slot = self
                    .slots
                    .iter_mut()
                    .take(queue as usize)
                    .find(|s| !s.pending)
                    .unwrap();
                let index = submitted / u64::from(block);
                let offset = p.offset(index, &mut rng);
                slot.index = index;
                if write {
                    if let Some((session, base)) = p.verify {
                        pattern(slot.buf.bytes(block), session, base + index)
                    } else {
                        rng.fill_bytes(&mut slot.buf.bytes(block)[..32]);
                    }
                }
                // SAFETY: Slot storage never moves during a request. Pending slots
                // are unavailable until their IOCP packet (success or failure).
                unsafe {
                    let ov = slot.ov.get();
                    *ov = std::mem::zeroed();
                    (*ov).Anonymous.Anonymous.Offset = offset as u32;
                    (*ov).Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
                    let f = self.file.as_raw_handle();
                    let ok = if write {
                        WriteFile(f, slot.buf.0, block, null_mut(), ov)
                    } else {
                        ReadFile(f, slot.buf.0, block, null_mut(), ov)
                    };
                    if ok == 0 && GetLastError() != ERROR_IO_PENDING {
                        return Err(io::Error::last_os_error().into());
                    }
                    slot.pending = true;
                }
                active += 1;
                submitted += u64::from(block);
            }
            if active == 0 {
                // Capacity verification can keep thousands of file handles alive.
                // Keep the buffers only for the current segment.
                if p.verify.is_some() || p.deadline.is_some() && block > 4096 {
                    self.slots.clear();
                }
                return Ok(done);
            }
            let (i, n) = match self.complete() {
                Ok(pair) => pair,
                Err(Failure::Io(_))
                    if self.slots.iter().filter(|s| s.pending).count() == active as usize
                        && last.elapsed() < Duration::from_secs(30) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            };
            last = Instant::now();
            if n != block {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            if !write && let Some((session, base)) = p.verify {
                let slot = &mut self.slots[i];
                verify(slot.buf.bytes(n), session, base + slot.index)?;
            }
            active -= 1;
            done += u64::from(n);
            m.progress(u64::from(n), done, p.bytes)?;
        }
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        if self.slots.iter().any(|s| s.pending) {
            unsafe {
                CancelIoEx(self.file.as_raw_handle(), null_mut());
            }
            while self.slots.iter().any(|s| s.pending) {
                let _ = self.complete();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iocp_round_trip_and_cleanup() {
        let dir = WorkDir::at(std::env::temp_dir()).unwrap();
        let path = dir.path.clone();
        let mut f = dir.open(0, 12 * MIB).unwrap();
        assert!(dir.open(0, 12 * MIB).is_err());
        let stop = AtomicBool::new(false);
        let mut meter = Meter {
            stop: &stop,
            send: &mut |_| {},
            start: Instant::now(),
            last: Instant::now(),
            last_bytes: 0,
            phase: Phase::Write,
            job: Job::seq(true),
            base: 0.,
            weight: 0.,
            samples: vec![],
        };
        for write in [true, false] {
            let pass = Pass {
                job: Job::seq(write),
                bytes: 12 * MIB,
                verify: Some((42, 16)),
                deadline: None,
            };
            assert_eq!(f.transfer(pass, &mut meter).unwrap(), 12 * MIB);
        }
        drop(f);
        drop(dir);
        assert!(!path.exists());
    }
}

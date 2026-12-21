//! Positioned, uncached I/O with one bounded worker per outstanding request.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{atomic::AtomicU64, mpsc},
    thread,
};

pub(super) struct WorkDir {
    path: PathBuf,
    dev: u64,
}
impl WorkDir {
    pub fn new(v: &Volume, raw: bool) -> Result<Self, Failure> {
        if raw {
            return Err(Failure::Unsupported);
        }
        let root = Path::new(&v.drive);
        let meta = root.metadata()?;
        if meta.dev() as u32 != v.serial || root.canonicalize()? != root {
            return Err(Failure::Changed);
        }
        Self::at(root)
    }
    fn at(root: &Path) -> Result<Self, Failure> {
        let path = root.join(format!(
            "USBscape-test-{:016x}",
            rand_core::OsRng.next_u64()
        ));
        let dev = root.metadata()?.dev();
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self { path, dev })
    }
    pub fn open(&self, index: usize, len: u64) -> Result<Queue, Failure> {
        let path = self.path.join(format!("{index}.bin"));
        let mut options = OpenOptions::new();
        options.create_new(true).mode(0o600).read(true).write(true);
        #[cfg(target_os = "linux")]
        options.custom_flags(libc::O_DIRECT | libc::O_DSYNC | libc::O_NOFOLLOW);
        #[cfg(target_os = "macos")]
        options.custom_flags(libc::O_NOFOLLOW | libc::O_SYNC);
        let file = options.open(&path)?;
        // Unlink while the file is open: kernel cleanup also works on process exit.
        fs::remove_file(&path)?;
        if file.metadata()?.dev() != self.dev {
            return Err(Failure::Changed);
        }
        #[cfg(target_os = "macos")]
        ffi::disable_cache(&file)?;
        file.set_len(len)?;
        Ok(Queue(file))
    }
}
impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.path);
    }
}
#[cfg(target_os = "macos")]
mod ffi {
    use super::*;
    use std::os::fd::AsRawFd;
    pub fn disable_cache(f: &File) -> io::Result<()> {
        // SAFETY: fd is borrowed from a live file for the duration of fcntl.
        if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_NOCACHE, 1) } == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}
pub(super) struct Queue(File);
impl Queue {
    pub fn transfer(&mut self, p: Pass, m: &mut Meter<'_>) -> Result<u64, Failure> {
        m.check()?;
        let file = &self.0;
        let next = AtomicU64::new(0);
        let failed = AtomicBool::new(false);
        let block = u64::from(p.job.block);
        let stop = m.stop;
        let count = p.bytes / block;
        let (send, recv) = mpsc::channel::<Result<u64, Failure>>();
        let mut total = 0;
        thread::scope(|scope| {
            for _ in 0..p.job.queue {
                let (next, failed, tx) = (&next, &failed, send.clone());
                scope.spawn(move || {
                    let worker = || -> Result<(), Failure> {
                        let mut rng = Xoshiro256PlusPlus::from_entropy();
                        let mut storage = vec![0u8; block as usize + 4096];
                        let start = storage.as_ptr().align_offset(4096);
                        let buf = &mut storage[start..start + block as usize];
                        rng.fill_bytes(buf);
                        let mut batch = 0;
                        loop {
                            if stop.load(Ordering::Relaxed) {
                                return Err(Failure::Cancelled);
                            }
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            if index >= count
                                || failed.load(Ordering::Relaxed)
                                || p.deadline.is_some_and(|t| Instant::now() >= t)
                            {
                                break;
                            }
                            let offset = p.offset(index, &mut rng);
                            if p.job.write {
                                if let Some((session, base)) = p.verify {
                                    pattern(buf, session, base + index)
                                } else {
                                    rng.fill_bytes(&mut buf[..32])
                                }
                                file.write_all_at(buf, offset)?;
                            } else {
                                file.read_exact_at(buf, offset)?;
                                if let Some((session, base)) = p.verify {
                                    verify(buf, session, base + index)?
                                }
                            }
                            batch += block;
                            if batch >= 65536 {
                                let _ = tx.send(Ok(batch));
                                batch = 0;
                            }
                        }
                        if batch != 0 {
                            let _ = tx.send(Ok(batch));
                        }
                        Ok(())
                    };
                    if let Err(e) = worker() {
                        failed.store(true, Ordering::Relaxed);
                        let _ = tx.send(Err(e));
                    }
                });
            }
            drop(send);
            for result in recv {
                let n = result?;
                total += n;
                m.progress(n, total, p.bytes)?;
            }
            if total != p.bytes && p.deadline.is_none() {
                return Err(Failure::Io("short transfer".into()));
            }
            if p.job.write {
                file.sync_data()?
            }
            Ok(total)
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_io_integrity_cancel_and_cleanup() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("keep"), "untouched").unwrap();
        let dir = WorkDir::at(root.path()).unwrap();
        let path = dir.path.clone();
        let mut f = dir.open(0, 8 * MIB).unwrap();
        let stop = AtomicBool::new(false);
        let mut m = Meter {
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
                bytes: 8 * MIB,
                verify: Some((43, 97)),
                deadline: None,
            };
            assert_eq!(f.transfer(pass, &mut m).unwrap(), 8 * MIB);
        }
        let pass = Pass {
            job: Job {
                write: false,
                block: 4096,
                queue: 32,
            },
            bytes: MIB,
            verify: None,
            deadline: None,
        };
        assert_eq!(f.transfer(pass, &mut m), Ok(MIB));
        stop.store(true, Ordering::Relaxed);
        assert_eq!(f.transfer(pass, &mut m), Err(Failure::Cancelled));
        drop(f);
        drop(dir);
        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(root.path().join("keep")).unwrap(),
            "untouched"
        );
    }
}

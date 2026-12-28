//! Turns a snapshot into concrete suggestions: which device to move where.
//! Only facts the hub reported are used. A port that already supports USB 3
//! means the cable or adapter is the likely cause, so no move is suggested.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Advice {
    /// Move the device from one free socket to another.
    Move {
        from: String,
        to: String,
        speed: Speed,
    },
    /// Every fast socket is taken; trade places with a slow device.
    Swap {
        from: String,
        with: String,
        speed: Speed,
    },
    /// The socket is fast enough. Suspect the cable, adapter or contact.
    Cable { port: String },
    /// Nobody knows whether the socket is fast. Cable first, then another one.
    Unsure { port: String },
    /// Slower than the device can do and no better socket is known.
    NoFasterPort { port: String },
    /// A bus-powered hub promises more current than it can take in.
    Power {
        hub: String,
        from: String,
        to: Option<String>,
        used: u32,
        budget: u32,
    },
}
impl Advice {
    /// Port of the device the advice is about.
    pub fn subject(&self) -> &str {
        match self {
            Self::Move { from, .. } | Self::Swap { from, .. } | Self::Power { from, .. } => from,
            Self::Cable { port } | Self::Unsure { port } | Self::NoFasterPort { port } => port,
        }
    }
    /// Socket worth highlighting on the map.
    pub fn target(&self) -> Option<&str> {
        match self {
            Self::Move { to, .. } => Some(to),
            Self::Swap { with, .. } => Some(with),
            Self::Power { to, .. } => to.as_deref(),
            _ => None,
        }
    }
}

struct Seat<'a> {
    port: &'a Port,
    root: usize,
    depth: usize,
}
fn seats<'a>(hub: &'a Hub, root: usize, depth: usize, out: &mut Vec<Seat<'a>>) {
    for port in &hub.ports {
        out.push(Seat { port, root, depth });
        if let Some(h) = port.device.as_ref().and_then(|d| d.hub.as_ref()) {
            seats(h, root, depth + 1, out);
        }
    }
}
fn free(p: &Port) -> bool {
    p.device.is_none() && p.error.is_none() && !p.internal
}

impl Snapshot {
    /// `power` returns the current a device asks for, in mA, when known.
    pub fn advice(&self, power: impl Fn(&str) -> Option<u16>) -> Vec<Advice> {
        let mut all = Vec::new();
        for (i, h) in self.roots.iter().enumerate() {
            // The same sockets are listed under a USB controller as well.
            if h.thunderbolt {
                continue;
            }
            seats(h, i, 0, &mut all);
        }
        let mut used = HashSet::new();
        let mut out = Vec::new();
        for seat in &all {
            let (port, Some(d)) = (seat.port, &seat.port.device) else {
                continue;
            };
            if !d.limited() || d.failed() || port.internal {
                continue;
            }
            let from = port.key.clone();
            if d.speed >= Speed::Super {
                out.push(Advice::NoFasterPort { port: from });
                continue;
            }
            if port.usb3 {
                out.push(Advice::Cable { port: from });
                continue;
            }
            // The free fast "port" could be the very same socket.
            if port.unpaired {
                out.push(Advice::Unsure { port: from });
                continue;
            }
            let speed = d.max_speed.min(Speed::Super);
            // Same controller first, then the shallowest socket: a port on the
            // computer beats one on a hub that shares its link.
            let mut fits: Vec<_> = all
                .iter()
                .filter(|s| {
                    s.port.usb3 && s.port.type_c == port.type_c && !used.contains(&s.port.key)
                })
                .collect();
            fits.sort_by_key(|s| (s.root != seat.root, s.depth));
            let pick = fits.iter().find(|s| free(s.port)).map(|s| {
                let to = s.port.key.clone();
                Advice::Move {
                    from: from.clone(),
                    to,
                    speed,
                }
            });
            let swap = || {
                fits.iter()
                    .find(|s| {
                        !s.port.internal
                            && s.port.device.as_ref().is_some_and(|o| {
                                o.hub.is_none()
                                    && !o.disk()
                                    && !o.failed()
                                    && o.speed != Speed::Unknown
                                    && o.max_speed <= Speed::High
                            })
                    })
                    .map(|s| Advice::Swap {
                        from: from.clone(),
                        with: s.port.key.clone(),
                        speed,
                    })
            };
            let advice = pick
                .or_else(swap)
                .unwrap_or(Advice::NoFasterPort { port: from.clone() });
            if let Some(t) = advice.target() {
                used.insert(t.to_owned());
            }
            out.push(advice);
        }
        for seat in &all {
            let Some(hub) = seat.port.device.as_ref().and_then(|d| d.hub.as_ref()) else {
                continue;
            };
            if !hub.bus_powered {
                continue;
            }
            let draws: Vec<_> = hub
                .ports
                .iter()
                .filter(|p| p.device.is_some())
                .filter_map(|p| Some((u32::from(power(&p.key)?), p)))
                .collect();
            let total: u32 = draws.iter().map(|d| d.0).sum();
            if total > hub.budget()
                && let Some((_, p)) = draws.iter().max_by_key(|d| d.0)
            {
                let to = all
                    .iter()
                    .filter(|s| {
                        s.depth == 0
                            && free(s.port)
                            && s.port.type_c == p.type_c
                            && !used.contains(&s.port.key)
                    })
                    .max_by_key(|s| s.port.usb3)
                    .map(|s| s.port.key.clone());
                used.extend(to.clone());
                out.push(Advice::Power {
                    hub: seat.port.key.clone(),
                    from: p.key.clone(),
                    to,
                    used: total,
                    budget: hub.budget(),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn device(speed: Speed, max_speed: Speed) -> Option<Device> {
        Some(Device {
            speed,
            max_speed,
            status: 1,
            ..Default::default()
        })
    }
    fn port(key: &str, usb3: bool, device: Option<Device>) -> Port {
        Port {
            key: key.into(),
            usb3,
            device,
            ..Default::default()
        }
    }
    fn plan(ports: Vec<Port>) -> Vec<Advice> {
        Snapshot {
            roots: vec![Hub {
                ports,
                ..Default::default()
            }],
            ..Default::default()
        }
        .advice(|_| None)
    }
    use Speed::*;
    #[test]
    fn two_drives_never_share_one_free_socket() {
        let a = plan(vec![
            port("a", false, device(High, Super)),
            port("b", false, device(High, Plus)),
            port("mouse", true, device(Full, Full)),
            port("free", true, None),
        ]);
        assert_eq!(
            a,
            [
                Advice::Move {
                    from: "a".into(),
                    to: "free".into(),
                    speed: Super
                },
                Advice::Swap {
                    from: "b".into(),
                    with: "mouse".into(),
                    speed: Super
                },
            ]
        );
    }
    #[test]
    fn blame_the_cable_when_the_socket_is_fast() {
        let a = plan(vec![
            port("a", true, device(High, Super)),
            port("free", true, None),
        ]);
        assert_eq!(a, [Advice::Cable { port: "a".into() }]);
    }
    #[test]
    fn a_socket_without_a_known_twin_is_not_blamed() {
        let mut slow = port("a", false, device(High, Plus));
        slow.unpaired = true;
        let a = plan(vec![port("maybe a", true, None), slow]);
        assert_eq!(a, [Advice::Unsure { port: "a".into() }]);
    }
    #[test]
    fn a_hub_is_slow_only_for_fast_devices() {
        let hub = |inside| {
            let mut d = device(High, Super);
            d.as_mut().unwrap().hub = Some(Hub {
                ports: vec![port("in", false, inside)],
                ..Default::default()
            });
            plan(vec![port("hub", false, d), port("free", true, None)])
        };
        assert_eq!(hub(None), []);
        assert_eq!(hub(device(Full, Full)), []);
        assert_eq!(hub(device(High, Super))[0].subject(), "hub");
    }
    #[test]
    fn never_point_at_internal_failed_or_different_sockets() {
        let mut internal = port("i", true, None);
        internal.internal = true;
        let mut broken = port("e", true, None);
        broken.error = Some(5);
        let mut c = port("c", true, None);
        c.type_c = true;
        let a = plan(vec![
            port("a", false, device(High, Super)),
            internal,
            broken,
            c,
            port("slow", false, None),
        ]);
        assert_eq!(a, [Advice::NoFasterPort { port: "a".into() }]);
    }
    #[test]
    fn overloaded_passive_hub() {
        let mut d = device(High, High).unwrap();
        d.hub = Some(Hub {
            bus_powered: true,
            ports: vec![
                port("disk", false, device(High, High)),
                port("led", false, device(Full, Full)),
            ],
            ..Default::default()
        });
        let s = Snapshot {
            roots: vec![Hub {
                ports: vec![port("hub", false, Some(d)), port("free", true, None)],
                ..Default::default()
            }],
            ..Default::default()
        };
        let a = s.advice(|k| Some(if k == "disk" { 480 } else { 100 }));
        assert_eq!(
            a,
            [Advice::Power {
                hub: "hub".into(),
                from: "disk".into(),
                to: Some("free".into()),
                used: 580,
                budget: 500
            }]
        );
        assert!(s.advice(|_| Some(100)).is_empty());
    }
}

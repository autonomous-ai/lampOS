//! A name's addresses raced, and the first to open kept first (#9658).
//!
//! lamp-dbda on 12 Dec 12:52 (the wire probe, #9658 c7645819101): of 14
//! connections to the near relay, 9 opened on a ~40 ms round trip and 5 on a
//! ~175 ms one, nothing between, and every request on a far one answered
//! about 200–330 ms later, kept or not. The voice keeps its connection, so a
//! far one stayed slow for every chat until it closed. The PM's ruling
//! (c7646035553): race the resolved addresses, keep the first to connect,
//! remember the winner for the name; on in the product, no switch.
//!
//! Every client in `net` ([`super::kept_builder`], [`super::fresh_builder`]:
//! the relay's chat, speech and warm, and Gemini's speech, search, history and
//! public JSON)
//! resolves names through [`Race`]. A name with one address is given back as
//! it is. With more, the first lookup in [`KEPT_FOR`] opens [`SAMPLES`] TCP
//! connections to each at once ([`RACE_PORT`]), and the first address all of
//! whose connections opened (so timed by its slower one) is remembered for
//! the name: every lookup after puts it first, so each new connection, a
//! warm's included, goes to it, the rest after it as the client's fallback.
//! The race's sockets are closed once it ends; the client connects anew. A
//! race none of whose tries opens within [`RACE_WITHIN`] changes nothing: the
//! addresses go back in the resolver's order, as before, and the name isn't
//! raced again for [`KEPT_FOR`], so a blocked port costs one bound, not one a
//! connection. A winner the name no longer resolves to is raced again.
//!
//! The journal says each race's result by place, never by address: `a relay
//! name's N addresses raced: the one at place R opened first in T ms; opened
//! by place …`, the places as the wire probe's `address=R/N` count them.

use futures_util::{
    future::BoxFuture,
    stream::{FuturesUnordered, StreamExt},
};
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::time::Instant;

/// The port a race opens to: the relay's names are HTTPS on their usual port.
/// A name served elsewhere still races here; when none opens, its order is
/// the resolver's, as before.
pub(crate) const RACE_PORT: u16 = 443;

/// How many connects a race opens to each address at once ([`Race::order`]).
/// An address finishes when all of them have opened, so it's timed by its
/// slower one. On lamp-dbda on 12 Dec 17:00 the near route's far address won
/// a race of one connect each at 37 ms, and every connection to it after took
/// 174 ms (#9658 c7649598879): it opens fast on about 5 connects of 20
/// (Backend3, c7648300163), the near two on 20 of 20. With two, it passes
/// about 1 time in 16, and must still beat the near ones.
pub(crate) const SAMPLES: usize = 2;

/// The longest a race waits for its first opening before the addresses go
/// back in the resolver's order. The far address of 12 Dec took ~175 ms.
pub(crate) const RACE_WITHIN: Duration = Duration::from_millis(1500);

/// How long a winner is kept for its name before the next lookup races again.
pub(crate) const KEPT_FOR: Duration = Duration::from_secs(600);

/// A name's addresses, for [`RACE_PORT`]: the lamp's resolver, or set ones in
/// a test.
pub(crate) type Lookup =
    Arc<dyn Fn(String) -> BoxFuture<'static, io::Result<Vec<SocketAddr>>> + Send + Sync>;

/// A try at opening `address`: a TCP connect on the lamp, closed again; set
/// delays in a test.
pub(crate) type Open = Arc<dyn Fn(SocketAddr) -> BoxFuture<'static, io::Result<()>> + Send + Sync>;

/// Where a race's result goes once its tries have ended or its bound passed:
/// the journal on the lamp ([`Raced::told`]).
pub(crate) type Tell = Arc<dyn Fn(Raced) + Send + Sync>;

/// The names' winners and how to race them ([`Race::order`]).
pub(crate) struct Race {
    lookup: Lookup,
    open: Open,
    tell: Tell,
    within: Duration,
    kept_for: Duration,
    /// Each name's winner, or `None` when its race opened nothing, and when.
    winners: Mutex<HashMap<String, (Option<IpAddr>, Instant)>>,
}

/// A race's result, by place among the name's addresses sorted (from 1), as
/// the wire probe counts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Raced {
    pub(crate) addresses: usize,
    /// Each place that opened, with its ms, soonest first.
    pub(crate) opened: Vec<(usize, u128)>,
}

impl Raced {
    fn told(&self) -> String {
        match self.opened.first() {
            Some((place, ms)) => format!(
                "lamp-voice second: a name's {} addresses raced: the one at place {place} opened first in {ms} ms; opened by place {}",
                self.addresses,
                self.opened
                    .iter()
                    .map(|(place, ms)| format!("{place}:{ms}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => format!(
                "lamp-voice second: a name's {} addresses raced: none opened in {} ms; tried in the resolver's order",
                self.addresses,
                RACE_WITHIN.as_millis()
            ),
        }
    }
}

impl Race {
    pub(crate) fn with(
        lookup: Lookup,
        open: Open,
        tell: Tell,
        within: Duration,
        kept_for: Duration,
    ) -> Self {
        Self {
            lookup,
            open,
            tell,
            within,
            kept_for,
            winners: Mutex::new(HashMap::new()),
        }
    }

    /// The lamp's: its own resolver, TCP connects, shared by every relay
    /// client in the process, so the chat's and speech's clients and the warm
    /// keep one winner per name.
    pub(crate) fn lamps() -> Arc<Self> {
        static LAMPS: OnceLock<Arc<Race>> = OnceLock::new();
        LAMPS
            .get_or_init(|| {
                let lookup: Lookup = Arc::new(|name| {
                    Box::pin(async move {
                        Ok(tokio::net::lookup_host((name.as_str(), RACE_PORT))
                            .await?
                            .collect())
                    })
                });
                let open: Open = Arc::new(|address| {
                    Box::pin(async move { tokio::net::TcpStream::connect(address).await.map(drop) })
                });
                let tell: Tell = Arc::new(|raced: Raced| eprintln!("{}", raced.told()));
                Arc::new(Self::with(lookup, open, tell, RACE_WITHIN, KEPT_FOR))
            })
            .clone()
    }

    /// `name`'s addresses, its kept winner first, raced when none is kept. A
    /// race gives back as soon as its first try opens; the rest are waited for
    /// apart, up to the bound, for its [`Tell`].
    pub(crate) async fn order(&self, name: &str) -> io::Result<Vec<SocketAddr>> {
        let mut found = (self.lookup)(name.to_owned()).await?;
        let mut seen = std::collections::HashSet::new();
        found.retain(|address| seen.insert(*address));
        if found.len() < 2 {
            return Ok(found);
        }
        let kept = self
            .winners
            .lock()
            .ok()
            .and_then(|winners| winners.get(name).copied())
            .filter(|(ip, at)| {
                at.elapsed() < self.kept_for
                    && ip.is_none_or(|ip| found.iter().any(|a| a.ip() == ip))
            });
        match kept {
            Some((Some(ip), _)) => return Ok(first(found, ip)),
            Some((None, _)) => return Ok(found),
            None => {}
        }
        let winner = self.race(&found).await;
        if let Ok(mut winners) = self.winners.lock() {
            winners.insert(name.to_owned(), (winner.map(|w| w.ip()), Instant::now()));
        }
        if let Some(winner) = winner {
            found = first(found, winner.ip());
        }
        Ok(found)
    }

    /// Every address opened at once: the first to open, if one does within
    /// the bound. The tries still going carry on apart until the bound, and
    /// each that opens is told with the first, by place, soonest first.
    async fn race(&self, found: &[SocketAddr]) -> Option<SocketAddr> {
        let places = sorted(found);
        let began = Instant::now();
        let until = began + self.within;
        let mut tries: FuturesUnordered<BoxFuture<'static, (usize, io::Result<()>)>> = found
            .iter()
            .map(|address| {
                // [`SAMPLES`] connects at once; the address is done when all
                // have opened, and fails with the first that fails.
                let opens: Vec<_> = (0..SAMPLES).map(|_| (self.open)(*address)).collect();
                let place = places
                    .iter()
                    .position(|a| a == address)
                    .map_or(0, |at| at + 1);
                let tried: BoxFuture<'static, _> = Box::pin(async move {
                    (
                        place,
                        futures_util::future::try_join_all(opens).await.map(drop),
                    )
                });
                tried
            })
            .collect();
        let mut opened = Vec::new();
        let winner = loop {
            match tokio::time::timeout_at(until, tries.next()).await {
                Ok(Some((place, Ok(())))) => {
                    opened.push((place, began.elapsed().as_millis()));
                    break Some(place);
                }
                Ok(Some((_, Err(_)))) => {}
                Ok(None) | Err(_) => break None,
            }
        };
        let addresses = found.len();
        let tell = self.tell.clone();
        if winner.is_some() && !tries.is_empty() {
            tokio::spawn(async move {
                let _ = tokio::time::timeout_at(until, async {
                    while let Some((place, result)) = tries.next().await {
                        if result.is_ok() {
                            opened.push((place, began.elapsed().as_millis()));
                        }
                    }
                })
                .await;
                tell(Raced { addresses, opened });
            });
        } else {
            tell(Raced { addresses, opened });
        }
        winner.map(|place| places[place - 1])
    }
}

/// The addresses in sorted order, as the places count them.
fn sorted(found: &[SocketAddr]) -> Vec<SocketAddr> {
    let mut sorted = found.to_vec();
    sorted.sort_unstable();
    sorted
}

/// `found` with the address on `ip` first, the rest in their order.
fn first(mut found: Vec<SocketAddr>, ip: IpAddr) -> Vec<SocketAddr> {
    if let Some(at) = found.iter().position(|a| a.ip() == ip) {
        let winner = found.remove(at);
        found.insert(0, winner);
    }
    found
}

/// The `net` clients' resolver: [`Race::order`], its result in the journal,
/// each address with port 0 so the client puts the URL's port on it.
#[derive(Clone)]
pub(crate) struct Resolver(pub(crate) Arc<Race>);

impl reqwest::dns::Resolve for Resolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let race = self.0.clone();
        let name = name.as_str().to_owned();
        Box::pin(async move {
            let found = race.order(&name).await?;
            let addrs: reqwest::dns::Addrs = Box::new(
                found
                    .into_iter()
                    .map(|mut address| {
                        address.set_port(0);
                        address
                    })
                    .collect::<Vec<_>>()
                    .into_iter(),
            );
            Ok(addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn at(ip: &str) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), RACE_PORT)
    }

    /// A race over what `addresses` holds, each address opening after its set
    /// ms (none: never), with its opens counted and its results kept.
    struct Fixture {
        race: Race,
        addresses: Arc<Mutex<Vec<SocketAddr>>>,
        opens: Arc<AtomicUsize>,
        told: Arc<Mutex<Vec<Raced>>>,
    }

    fn fixture(addresses: Vec<SocketAddr>, delays: HashMap<SocketAddr, Option<u64>>) -> Fixture {
        let addresses = Arc::new(Mutex::new(addresses));
        let opens = Arc::new(AtomicUsize::new(0));
        let told = Arc::new(Mutex::new(Vec::new()));
        let given = addresses.clone();
        let lookup: Lookup = Arc::new(move |_| {
            let found = given.lock().unwrap().clone();
            Box::pin(async move { Ok(found) })
        });
        let counted = opens.clone();
        let open: Open = Arc::new(move |address| {
            counted.fetch_add(1, Ordering::SeqCst);
            let delay = delays.get(&address).copied().flatten();
            Box::pin(async move {
                match delay {
                    Some(ms) => {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        Ok(())
                    }
                    None => std::future::pending().await,
                }
            })
        });
        let kept = told.clone();
        let tell: Tell = Arc::new(move |raced| kept.lock().unwrap().push(raced));
        Fixture {
            race: Race::with(lookup, open, tell, Duration::from_millis(400), KEPT_FOR),
            addresses,
            opens,
            told,
        }
    }

    /// #9658 (12 Dec): the near address opens first and is put first at
    /// once, without waiting for the far one; the rest are told when they
    /// open. The next lookup races nothing and puts it first again.
    #[tokio::test(start_paused = true)]
    async fn the_first_address_to_open_is_put_first_at_once_and_kept_for_the_name() {
        let (far, near, other) = (at("192.0.2.1"), at("192.0.2.2"), at("192.0.2.3"));
        let f = fixture(
            vec![far, near, other],
            HashMap::from([(far, Some(175)), (near, Some(40)), (other, Some(60))]),
        );
        let began = Instant::now();
        assert_eq!(
            f.race.order("relay.example").await.unwrap(),
            vec![near, far, other]
        );
        assert_eq!(
            began.elapsed(),
            Duration::from_millis(40),
            "given back at the first opening"
        );
        assert!(
            f.told.lock().unwrap().is_empty(),
            "told once the rest have opened"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            *f.told.lock().unwrap(),
            vec![Raced {
                addresses: 3,
                opened: vec![(2, 40), (3, 60), (1, 175)]
            }]
        );
        assert_eq!(
            f.race.order("relay.example").await.unwrap(),
            vec![near, far, other]
        );
        assert_eq!(
            f.opens.load(Ordering::SeqCst),
            3 * SAMPLES,
            "the kept winner races nothing"
        );
        assert_eq!(f.told.lock().unwrap().len(), 1);
    }

    /// One address, or none opening in time: the resolver's order, as before.
    /// A race that opened nothing isn't run again for [`KEPT_FOR`].
    #[tokio::test(start_paused = true)]
    async fn one_address_or_none_opening_leaves_the_resolvers_order() {
        let (a, b) = (at("192.0.2.1"), at("192.0.2.2"));
        let lone = fixture(vec![a], HashMap::new());
        assert_eq!(lone.race.order("one.example").await.unwrap(), vec![a]);
        assert_eq!(
            lone.opens.load(Ordering::SeqCst),
            0,
            "one address is never raced"
        );
        assert!(lone.told.lock().unwrap().is_empty());

        let hung = fixture(vec![b, a], HashMap::from([(a, None), (b, None)]));
        let began = Instant::now();
        assert_eq!(hung.race.order("hung.example").await.unwrap(), vec![b, a]);
        assert_eq!(
            began.elapsed(),
            Duration::from_millis(400),
            "the bound, then as before"
        );
        assert_eq!(
            *hung.told.lock().unwrap(),
            vec![Raced {
                addresses: 2,
                opened: Vec::new()
            }]
        );
        let began = Instant::now();
        assert_eq!(hung.race.order("hung.example").await.unwrap(), vec![b, a]);
        assert_eq!(
            began.elapsed(),
            Duration::ZERO,
            "not raced again within KEPT_FOR"
        );
        assert_eq!(hung.opens.load(Ordering::SeqCst), 2 * SAMPLES);
        tokio::time::advance(KEPT_FOR).await;
        let _ = hung.race.order("hung.example").await.unwrap();
        assert_eq!(
            hung.opens.load(Ordering::SeqCst),
            4 * SAMPLES,
            "after KEPT_FOR: raced again"
        );
    }

    /// A kept winner the name no longer resolves to, or one older than
    /// [`KEPT_FOR`], is raced again.
    #[tokio::test(start_paused = true)]
    async fn a_winner_gone_from_the_name_or_kept_too_long_is_raced_again() {
        let (a, b, c) = (at("192.0.2.1"), at("192.0.2.2"), at("192.0.2.3"));
        let f = fixture(
            vec![a, b],
            HashMap::from([(a, Some(50)), (b, Some(10)), (c, Some(80))]),
        );
        assert_eq!(f.race.order("r.example").await.unwrap(), vec![b, a]);
        *f.addresses.lock().unwrap() = vec![a, c];
        assert_eq!(
            f.race.order("r.example").await.unwrap(),
            vec![a, c],
            "b gone: a wins"
        );
        assert_eq!(f.opens.load(Ordering::SeqCst), 4 * SAMPLES);
        tokio::time::advance(KEPT_FOR).await;
        let _ = f.race.order("r.example").await.unwrap();
        assert_eq!(
            f.opens.load(Ordering::SeqCst),
            6 * SAMPLES,
            "kept for its time: raced again"
        );
    }

    /// A try that fails at once doesn't win; the next to open does.
    #[tokio::test(start_paused = true)]
    async fn a_try_that_fails_is_passed_over() {
        let (a, b) = (at("192.0.2.1"), at("192.0.2.2"));
        let lookup: Lookup = Arc::new(move |_| Box::pin(async move { Ok(vec![a, b]) }));
        let open: Open = Arc::new(move |address| {
            Box::pin(async move {
                if address == a {
                    Err(io::Error::other("refused"))
                } else {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Ok(())
                }
            })
        });
        let race = Race::with(
            lookup,
            open,
            Arc::new(|_| {}),
            Duration::from_millis(400),
            KEPT_FOR,
        );
        assert_eq!(race.order("r.example").await.unwrap(), vec![b, a]);
    }

    /// #9658 (17:00 on lamp-dbda): the far address opened fast once in the
    /// race and slow on every connection after. Timed by its slower connect,
    /// it loses to a near one that opens fast every time.
    #[tokio::test(start_paused = true)]
    async fn an_address_fast_once_and_slow_once_loses_to_one_fast_every_time() {
        let (far, near) = (at("192.0.2.1"), at("192.0.2.2"));
        let calls = Arc::new(Mutex::new(HashMap::<SocketAddr, usize>::new()));
        let lookup: Lookup = Arc::new(move |_| Box::pin(async move { Ok(vec![far, near]) }));
        let counted = calls.clone();
        let open: Open = Arc::new(move |address| {
            let nth = {
                let mut calls = counted.lock().unwrap();
                let nth = calls.entry(address).or_default();
                *nth += 1;
                *nth
            };
            // The far address: 20 ms on its first connect, 175 on its second.
            let ms = match (address == far, nth) {
                (true, 1) => 20,
                (true, _) => 175,
                (false, _) => 40,
            };
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                Ok(())
            })
        });
        let told = Arc::new(Mutex::new(Vec::new()));
        let kept = told.clone();
        let tell: Tell = Arc::new(move |raced| kept.lock().unwrap().push(raced));
        let race = Race::with(lookup, open, tell, Duration::from_millis(400), KEPT_FOR);
        assert_eq!(race.order("r.example").await.unwrap(), vec![near, far]);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            *told.lock().unwrap(),
            vec![Raced {
                addresses: 2,
                opened: vec![(2, 40), (1, 175)]
            }]
        );
    }

    /// The journal's line says places and ms, never an address.
    #[test]
    fn the_journal_line_tells_places_never_addresses() {
        let told = Raced {
            addresses: 3,
            opened: vec![(2, 41), (3, 43), (1, 176)],
        }
        .told();
        assert_eq!(
            told,
            "lamp-voice second: a name's 3 addresses raced: the one at place 2 opened first in 41 ms; opened by place 2:41 3:43 1:176"
        );
        assert!(!told.contains("192.0.2"));
    }

    /// The resolver gives the order with port 0, so the client puts the URL's
    /// port on each address.
    #[tokio::test(start_paused = true)]
    async fn the_resolver_gives_the_order_with_port_0() {
        use reqwest::dns::Resolve;
        let (a, b) = (at("192.0.2.1"), at("192.0.2.2"));
        let f = fixture(vec![a, b], HashMap::from([(a, Some(100)), (b, Some(20))]));
        let addrs: Vec<SocketAddr> = Resolver(Arc::new(f.race))
            .resolve("relay.example".parse().unwrap())
            .await
            .unwrap()
            .collect();
        assert_eq!(
            addrs,
            vec![
                "192.0.2.2:0".parse().unwrap(),
                "192.0.2.1:0".parse::<SocketAddr>().unwrap()
            ]
        );
    }
}

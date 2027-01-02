//! Keeps the shapes and colours of all dragons that are to be seen, so each is only made once.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, mpsc};

use rayon::prelude::*;
use world::skin::Skin;

use crate::body::{Figure, Point, Tailor};
use crate::coat::Coat;
use crate::{Catalogue, Look};

/// Steps from an adult to a hatchling. A dragon that grows gets a new shape with each.
const AGES: f32 = 160.0;
/// How many calls long a shape stays that nobody asks for. The game calls two or three times for each picture.
const KEPT: u64 = 1200;

/// What one dragon looks like at its age.
#[derive(Clone, Debug, Default)]
pub struct Dress {
    pub figure: Figure,
    pub points: Vec<Point>,
    pub coat: Coat,
}

/// A look, and how young it is in steps.
type Key = (Look, u16);

fn key(&(look, young): &(Look, f32)) -> Key {
    (look, (young.clamp(0.0, 1.0) * AGES).round() as u16)
}

fn sew(tailor: &Tailor, catalogue: &Catalogue, (look, age): Key) -> Arc<Dress> {
    let (values, young) = (catalogue.values(&look), f32::from(age) / AGES);
    let points = tailor.points(&values, young);
    let figure = tailor.figure(&values, young, &points);
    Arc::new(Dress { figure, points, coat: Coat::new(&values, young) })
}

pub struct Wardrobe {
    tailor: Arc<Tailor>,
    catalogue: Arc<Catalogue>,
    /// Each with the last call that asked for it.
    made: HashMap<Key, (Arc<Dress>, u64)>,
    calls: u64,
    workshop: Option<Workshop>,
}

/// Makes shapes on a thread of its own, one after the other. It ends with the wardrobe.
struct Workshop {
    orders: mpsc::Sender<Key>,
    done: Mutex<mpsc::Receiver<(Key, Arc<Dress>)>>,
    waits: HashSet<Key>,
}

impl Workshop {
    fn open(tailor: Arc<Tailor>, catalogue: Arc<Catalogue>) -> Self {
        let (orders, all) = mpsc::channel();
        let (give, done) = mpsc::channel();
        let work = move || {
            for key in all {
                if give.send((key, sew(&tailor, &catalogue, key))).is_err() {
                    break;
                }
            }
        };
        std::thread::Builder::new().name("shapes".into()).spawn(work).expect("a thread");
        Self { orders, done: Mutex::new(done), waits: HashSet::new() }
    }
}

impl Wardrobe {
    /// `skin` is the model of a dragon.
    pub fn new(skin: &Skin, catalogue: Catalogue) -> Result<Self, String> {
        let (tailor, catalogue) = (Arc::new(Tailor::new(skin)?), Arc::new(catalogue));
        Ok(Self { tailor, catalogue, made: HashMap::new(), calls: 0, workshop: None })
    }

    /// From now on traits mean something else.
    pub fn tune(&mut self, catalogue: Catalogue) {
        (self.catalogue, self.made, self.workshop) = (Arc::new(catalogue), HashMap::new(), None);
    }

    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    /// One for each dragon: its look, and how young it is, from 0 to 1. Those that nobody asked for in a while go away.
    /// This makes what is missing, which takes some milliseconds for each.
    pub fn dress(&mut self, dragons: &[(Look, f32)]) -> Vec<Arc<Dress>> {
        self.calls += 1;
        let mut seen = HashSet::new();
        let missing: Vec<Key> = dragons.iter().map(key).filter(|key| !self.made.contains_key(key) && seen.insert(*key)).collect();
        let made: Vec<_> = missing.par_iter().map(|&key| (key, sew(&self.tailor, &self.catalogue, key))).collect();
        self.keep(made);
        dragons.iter().filter_map(|dragon| self.worn(dragon)).collect()
    }

    /// The same without waiting. What is missing is made beside the game, one after the other, and there is none until then.
    pub fn ask(&mut self, dragons: &[(Look, f32)]) -> Vec<Option<Arc<Dress>>> {
        self.calls += 1;
        let shop = self.workshop.get_or_insert_with(|| Workshop::open(self.tailor.clone(), self.catalogue.clone()));
        let made: Vec<_> = shop.done.get_mut().expect("nobody else looks there").try_iter().collect();
        made.iter().for_each(|(key, _)| _ = shop.waits.remove(key));
        for key in dragons.iter().map(key) {
            let there = self.made.contains_key(&key) || made.iter().any(|one| one.0 == key);
            if !there && shop.waits.insert(key) {
                shop.orders.send(key).expect("the thread that makes shapes stopped");
            }
        }
        self.keep(made);
        dragons.iter().map(|dragon| self.worn(dragon)).collect()
    }

    fn keep(&mut self, made: Vec<(Key, Arc<Dress>)>) {
        let now = self.calls;
        if !made.is_empty() {
            self.made.retain(|_, (_, last)| *last + KEPT > now);
            self.made.extend(made.into_iter().map(|(key, dress)| (key, (dress, now))));
        }
    }

    fn worn(&mut self, dragon: &(Look, f32)) -> Option<Arc<Dress>> {
        let (dress, last) = self.made.get_mut(&key(dragon))?;
        *last = self.calls;
        Some(dress.clone())
    }
}

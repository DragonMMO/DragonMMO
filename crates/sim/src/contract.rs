//! Compares what each system says about itself in the ontology with what its compiled code can reach. The ECS knows that
//! exactly, because it needs it to run systems side by side.
//!
//! What this can't see: change inside a type that hides it, and what an exclusive system does. There is one of those.

use std::any::type_name;
use std::collections::BTreeMap;

use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{BoxedSystem, SystemAccess};

use crate::births::{Kind, MayRemove, MaySpawn};

/// What a system says that it touches, by the names of the types.
pub(crate) struct Contract {
    name: &'static str,
    system: BoxedSystem,
    world: World,
    /// Everything that the ECS itself brings along comes before this one.
    own: usize,
    names: BTreeMap<ComponentId, &'static str>,
    reads: Vec<ComponentId>,
    writes: Vec<ComponentId>,
    with: Vec<ComponentId>,
    without: Vec<ComponentId>,
    /// Whether it may change something later than in its own turn, as spawning does.
    defers: bool,
    exclusive: bool,
}

impl Contract {
    #[allow(clippy::disallowed_types)]
    pub fn of<M>(name: &'static str, system: impl IntoSystem<(), (), M>) -> Self {
        let world = World::new();
        let own = world.components().len();
        Self {
            name,
            system: Box::new(IntoSystem::into_system(system)),
            world,
            own,
            names: BTreeMap::new(),
            reads: Vec::new(),
            writes: Vec::new(),
            with: Vec::new(),
            without: Vec::new(),
            defers: false,
            exclusive: false,
        }
    }

    pub fn exclusive<M>(name: &'static str, system: impl IntoSystem<(), (), M>) -> Self {
        Self { exclusive: true, ..Self::of(name, system) }
    }

    fn id<T: Component>(&mut self) -> ComponentId {
        let id = self.world.register_component::<T>();
        self.names.insert(id, type_name::<T>());
        id
    }

    pub fn reads<T: Component>(mut self) -> Self {
        let id = self.id::<T>();
        self.reads.push(id);
        self
    }

    pub fn writes<T: Component>(mut self) -> Self {
        let id = self.id::<T>();
        self.writes.push(id);
        self
    }

    /// Reads the numbers of a definition.
    pub fn uses<T: Component>(self) -> Self {
        self.reads::<T>()
    }

    #[allow(dead_code)] // Whether any system needs it is up to the ontology.
    pub fn only_with<T: Component>(mut self) -> Self {
        let id = self.id::<T>();
        self.with.push(id);
        self
    }

    pub fn only_without<T: Component>(mut self) -> Self {
        let id = self.id::<T>();
        self.without.push(id);
        self
    }

    pub fn spawns<K: Kind>(self) -> Self {
        Self { defers: true, ..self.reads::<MaySpawn<K>>() }
    }

    pub fn removes<K: Kind>(self) -> Self {
        Self { defers: true, ..self.reads::<MayRemove<K>>() }
    }

    /// In what the code differs from what the system says.
    pub fn broken(mut self) -> Vec<String> {
        let access = match self.system.initialize(&mut self.world) {
            SystemAccess::Shared(access) => access,
            SystemAccess::None => Default::default(),
            SystemAccess::Exclusive if self.exclusive => return Vec::new(),
            SystemAccess::Exclusive => return vec![format!("{} takes the whole world, but doesn't say why", self.name)],
        };
        if self.exclusive {
            return vec![format!("{} says that it needs the whole world, but it doesn't", self.name)];
        }
        let all = access.combined_access();
        let (Some(touched), Some(changed)) = (all.reads().as_finite_set(), all.writes().as_finite_set()) else {
            return vec![format!("{} can reach every component there is", self.name)];
        };
        let own = |id: &ComponentId| id.index() >= self.own;
        let changed: Vec<_> = changed.iter().filter(own).collect();
        let read: Vec<_> = touched.iter().filter(own).filter(|id| !changed.contains(id)).collect();
        let mut filters = [Vec::new(), Vec::new()];
        for query in access.filtered_accesses() {
            filters[0].extend(query.with_filters().filter(own).filter(|id| !touched.contains(*id)));
            filters[1].extend(query.without_filters().filter(own));
            // Whether an entity has something also says something about it.
            let present = query.access().archetypal().iter().filter(own).filter(|id| !touched.contains(*id));
            filters[0].extend(present.filter(|id| query.without_filters().all(|other| other != *id)));
        }
        let [with, without] = filters;
        let mut wrong = Vec::new();
        if self.system.has_deferred() && !self.defers {
            wrong.push(format!("{} changes something later than in its own turn, but doesn't say that it spawns or removes", self.name));
        }
        for (how, said, found) in [
            ("reads", &self.reads, read),
            ("changes", &self.writes, changed),
            ("asks only for the presence of", &self.with, with),
            ("asks only for the absence of", &self.without, without),
        ] {
            let name = |id: &ComponentId| self.names.get(id).map_or_else(|| self.unknown(*id), |name| (*name).into());
            wrong.extend(
                found.iter().filter(|id| !said.contains(id)).map(|id| format!("{} {how} {}, but doesn't say so", self.name, name(id))),
            );
            wrong.extend(
                said.iter()
                    .filter(|id| !found.contains(id))
                    .map(|id| format!("{} says that it {how} {}, but it doesn't", self.name, name(id))),
            );
        }
        wrong.sort();
        wrong.dedup();
        wrong
    }

    /// The name of something that the contract doesn't have.
    fn unknown(&self, id: ComponentId) -> String {
        self.world.components().get_name(id).map_or_else(|| format!("{id:?}"), |name| name.to_string())
    }
}

mod tests {
    #![allow(clippy::disallowed_types)] // These systems are meant to be wrong.

    use super::*;

    #[test]
    fn every_system_does_what_it_says() {
        let wrong: Vec<_> = crate::contracts::all().into_iter().flat_map(Contract::broken).collect();
        assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
    }

    #[derive(Component)]
    struct Wool;
    impl Kind for Wool {
        type New = Wool;
        type Mark = Wool;
    }
    #[derive(Component)]
    struct Horns;
    #[derive(Resource)]
    struct Grass;

    fn shear(_grass: Res<Grass>, _sheep: Query<&mut Wool, Without<Horns>>) {}
    fn everything(_: &mut World) {}
    fn anyone(_: Query<EntityMut>) {}

    fn broken<M>(system: impl IntoSystem<(), (), M>, says: impl Fn(Contract) -> Contract) -> String {
        says(Contract::of("shear", system)).broken().join("; ")
    }

    #[test]
    fn a_contract_that_fits_is_accepted() {
        assert_eq!(broken(shear, |it| it.uses::<Grass>().writes::<Wool>().only_without::<Horns>()), "");
    }

    #[test]
    fn whatever_is_left_out_or_made_up_is_named() {
        let quiet = broken(shear, |it| it.writes::<Wool>().only_without::<Horns>());
        assert!(quiet.contains("shear reads") && quiet.contains("but doesn't say so"), "{quiet}");
        let less = broken(shear, |it| it.uses::<Grass>().reads::<Wool>().only_without::<Horns>());
        assert!(less.contains("shear changes") && less.contains("Wool, but doesn't say so"), "{less}");
        let filter = broken(shear, |it| it.uses::<Grass>().writes::<Wool>());
        assert!(filter.contains("asks only for the absence of"), "{filter}");
        let more = broken(shear, |it| it.uses::<Grass>().writes::<Wool>().only_without::<Horns>().writes::<Horns>());
        assert!(more.contains("says that it changes") && more.contains("Horns, but it doesn't"), "{more}");
    }

    #[test]
    fn nobody_takes_more_than_anyone_can_check() {
        assert!(broken(everything, |it| it).contains("takes the whole world"));
        assert!(broken(anyone, |it| it).contains("every component"));
        let says = Contract::exclusive("shear", shear).broken().join("; ");
        assert!(says.contains("says that it needs the whole world, but it doesn't"), "{says}");
    }

    #[test]
    fn whoever_spawns_shows_it() {
        fn lamb(_: crate::births::Spawner<Wool>) {}
        assert!(broken(lamb, |it| it).contains("but doesn't say so"));
        assert_eq!(broken(lamb, |it| it.spawns::<Wool>()), "");
    }

    #[test]
    fn nobody_changes_or_asks_something_behind_the_scenes() {
        fn later(_: ParallelCommands) {}
        assert!(broken(later, |it| it).contains("changes something later"));
        fn asks(_: Query<Has<Horns>>) {}
        assert!(broken(asks, |it| it).contains("asks only for the presence of"));
        assert_eq!(broken(asks, |it| it.only_with::<Horns>()), "");
        fn both(_: Query<Has<Horns>>, _: Query<&Wool, Without<Horns>>) {}
        assert!(broken(both, |it| it.reads::<Wool>().only_without::<Horns>()).contains("asks only for the presence of"));
        assert_eq!(broken(both, |it| it.reads::<Wool>().only_without::<Horns>().only_with::<Horns>()), "");
    }

    #[test]
    #[should_panic(expected = "may only take away what it says")]
    fn nobody_takes_away_another_kind() {
        fn cull(mut gone: crate::births::Remover<Wool>, all: Query<Entity>) {
            all.iter().for_each(|entity| gone.remove(entity));
        }
        let mut world = World::new();
        crate::births::permit::<Wool>(&mut world);
        world.spawn(Horns);
        world.run_system_cached(cull).unwrap();
    }
}

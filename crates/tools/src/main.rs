//! Tools for making and checking what the game needs.

mod animals;
mod blocks;
mod compare;
mod creature;
mod creature_picture;
mod duels;
mod film;
mod flowers;
mod herds;
mod island;
mod looks;
mod models;
#[path = "../../sim/tests/pastures/mod.rs"]
mod pastures;
mod picture;
mod pops;
mod portraits;
mod rocks;
mod shots;
mod simpler;
mod speed;
mod textures;
mod trout;
mod twigs;

use std::path::{Path, PathBuf};

const HELP: &str = "\
cargo run --release -p tools -- <what>

  fetch [pack]...   gets the large assets that fit this version. Without a name it gets all that the game
                    needs. The pack dragon is for work on the model. The word replace puts files back that
                    were changed here, and from <folder> takes the packs out of a folder
  pack <folder> [pack]...   makes packs of the large assets that have changed, or only some of them. A creature has
                    two: creature-<name> is what the game loads, and <name> is the work on its model
  island [folder]   makes the island in assets/island, and pictures of it in the folder
  looks <file> <view> <looks>  a sheet of dragons that look different. The view is stands, side, behind, above, open, head,
                    face, flank, neck or young, and a look is a number for one by chance, usual, or the name of a
                    known look. With the word large, each picture is as large as a screen
  dragon, trout     turn the models in art into the files that the game loads. dragon shape leaves the
                    textures as they are, which is quicker
  creature <name> [picture]  the same for a creature, such as sheep, as art/<name>/model.json says it, and its
                    picture for the bestiary. With the word picture only that
  herds [folder]    a map for each creature: where it likes the ground, its regions, and where its herds begin in
                    many worlds. Fails if a herd finds no good place somewhere
  rocks             makes the models of cliffs and boulders
  flowers           makes the models of flowers and tall grass, and their textures
  twigs             connects loose twigs in the models of trees
  textures          makes textures of the ground
  portraits         takes the pictures that stand in for far trees
  models            lists the models and textures, and checks that all are there
  shots <folder> <spot>...  takes pictures. A spot is lookout, the name of a place, or
                    name=east,up,south,yaw,pitch,hour with angles in degrees. A height with a
                    plus is above the ground. name=flight,0.35 is a place on the flight of speed
  compare <old folder> <new folder> [folder]   compares pictures of the same name, and marks what changed
  film <folder> [kilograms] [scene]...  shows how a dragon moves, in sheets of pictures. The word
                    reflexes among the scenes lets it fly on those, and not on key poses, and the name
                    of a creature lets it hunt those, and not sheep. look=5 or look=usual says how it looks
  duels             lets the minds of opponents fight each other many times, and counts what happens.
                    With the word circles, the first of each pair only flies in circles. With words
                    such as turns_speed=5 it tries other numbers than those in the ontology.
                    trace [pair] [number] shows one of these fights, twice a second.
                    film <folder> [pair] [number] [blows] takes pictures of the blows in it
  speed [slower]    flies around the island and measures what each pass costs. With a number, it
                    shows how the drawing scale holds 60 frames on a card so many times slower
  speed hours       flies once for each hour of the day
  speed across      flies in a minute from the western end of the world to the eastern one, and
                    shows how much memory that takes on the way
  speed together [copies] [quality] [hour]   runs that many copies of the game at once at 60 frames
  pops [folder]     looks for things that pop in on the same flight, with pictures of the worst";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut words = std::env::args().skip(1);
    match words.next().as_deref() {
        Some("fetch") => Ok(packs::fetch(Path::new("."), &words.collect::<Vec<_>>())?),
        Some("pack") => Ok(packs::pack(
            Path::new("."),
            Path::new(&words.next().ok_or("pack needs a folder for the packs")?),
            &words.collect::<Vec<_>>(),
        )?),
        Some("island") => {
            let pictures = words.next().map(PathBuf::from);
            Ok(island::make(Path::new("assets/island"), pictures.as_deref())?)
        }
        Some("dragon") => {
            let pictures = words.next().as_deref() != Some("shape");
            animals::make(Path::new("art"), Path::new("assets"), pictures)
        }
        Some("looks") => {
            let words: Vec<String> = words.collect();
            let [path, what, looks @ ..] = &words[..] else { return Err("say which file, which view, and which looks".into()) };
            looks::sheet(Path::new(path), what, looks)
        }
        Some("creature") => {
            let (name, assets) = (words.next().ok_or("Which creature?")?, Path::new("assets"));
            if words.next().as_deref() != Some("picture") {
                creature::make(&name, Path::new("art"), assets)?;
            }
            creature_picture::take(&name, assets)
        }
        Some("herds") => {
            let folder = words.next().map_or_else(|| std::env::temp_dir().join("herds"), PathBuf::from);
            herds::show(Path::new("assets"), &folder)
        }
        Some("trout") => trout::make(Path::new("art"), Path::new("assets")),
        Some("rocks") => Ok(rocks::make()?),
        Some("flowers") => Ok(flowers::make()?),
        Some("twigs") => Ok(twigs::make()?),
        Some("textures") => Ok(textures::make()?),
        Some("portraits") => portraits::make(),
        Some("models") => Ok(models::check()?),
        Some("speed") => match words.next().as_deref() {
            Some("together") => {
                let copies = words.next().map_or(Ok(7), |word| word.parse())?;
                let quality = words.next().unwrap_or("High".into());
                speed::together(copies, &quality, words.next().map_or(Ok(10.0), |word| word.parse())?)
            }
            Some("hours") => speed::hours(),
            Some("across") => speed::across(),
            Some("one") => {
                let mut word = || words.next().ok_or("speed together starts these");
                speed::one(&word()?, word()?.parse()?, word()?.parse()?, word()?.parse()?)
            }
            Some(slower) => speed::pace(slower.parse()?),
            None => speed::measure(),
        },
        Some("duels") => duels::run(&words.collect::<Vec<_>>()),
        Some("pops") => pops::find(words.next().map(PathBuf::from).as_deref()),
        Some("compare") => {
            let mut folder = || words.next().map(PathBuf::from);
            let (old, new) = (folder().ok_or("which pictures?")?, folder().ok_or("compare them with which?")?);
            compare::folders(&old, &new, folder().as_deref())
        }
        Some("film") => {
            let folder = PathBuf::from(words.next().unwrap_or("target/film".into()));
            let mass = words.next().map_or(Ok(flight::anatomy::ADULT), |word| word.parse())?;
            film::make(&folder, mass, &words.collect::<Vec<_>>())
        }
        Some("shots") => {
            let folder = PathBuf::from(words.next().unwrap_or("target/shots".into()));
            let spots: Vec<String> = words.collect();
            shots::take(&folder, [1600, 900], &spots, render::Quality::High.into())
        }
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

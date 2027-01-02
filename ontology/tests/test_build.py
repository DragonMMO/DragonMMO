"""Breaks a copy of the real ontology in one way at a time, and expects the build to say what is wrong."""

from __future__ import annotations

from collections.abc import Callable

import pytest
from conftest import Case, Copy, real

from dragon_ontology import cli, code, effects, game, rust, sides, structure
from dragon_ontology.cli import find_problems, generate
from dragon_ontology.model import ENFORCERS, OntologyError, load

NEEDS = "ontology/data/dragon/needs.jsonld"
SCHEMA, SHAPES = "ontology/schema/dragon/needs.ttl", "ontology/shapes/dragon/needs.ttl"
CORE, STATE, RULES = "ontology/schema/core.ttl", "ontology/schema/state.ttl", "ontology/rules.ttl"
LIVE = "crates/sim/src/systems/live.rs"
REGIONS = "ontology/data/regions.jsonld"
ENDURE = "crates/sim/src/systems/endure.rs"
USED_BESIDES = '    dragon:usedBesides "Orders find the dragon of their player by it, and snapshots tell a client which one is theirs." ;\n'


def test_the_real_ontology_is_sound() -> None:
    assert find_problems(real()) == []


def test_generating_twice_gives_the_same_files() -> None:
    assert generate(real()) == generate(load(cli.ROOT))


def test_what_is_generated_is_up_to_date() -> None:
    assert cli.stale(generate(real())) == []


INPUT = {
    "true for a number": Case(lambda c: c.set("TheDiet", rawIsWorth=True), "TheDiet.rawIsWorth must be a number, not true"),
    "text for a number": Case(lambda c: c.set("TheDiet", rawIsWorth="1"), 'TheDiet.rawIsWorth must be a number, not "1"'),
    "a fraction for a whole number": Case(lambda c: c.set("System_Live", order=1.5), "System_Live.order must be a whole number"),
    "a number for text": Case(lambda c: c.set("TheDiet", summary=5), "TheDiet.summary must be text, not 5"),
    "infinity": Case(lambda c: c.set("TheDiet", rawIsWorth=float("inf")), "TheDiet.rawIsWorth is too large, or not a number"),
    "more than the most": Case(
        lambda c: c.set("TheDiet", fullBellyMinutes=5000.0), "the dragon gets hungry more slowly with more of it), but the most is 600"
    ),
    "less than the least": Case(lambda c: c.set("TheDiet", fullBellyMinutes=-1), "TheDiet.fullBellyMinutes is -1 (Minutes"),
    "null": Case(lambda c: c.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": null'), "TheDiet.rawIsWorth is null"),
    "a list for one value": Case(lambda c: c.set("TheDiet", rawIsWorth=[1.0]), "TheDiet.rawIsWorth holds one value, not a list"),
    "one value for a list": Case(lambda c: c.set("System_Live", reads="dragon:Body"), "System_Live.reads is a list, even with one value"),
    "an empty list": Case(lambda c: c.set("System_Live", reads=[]), "System_Live.reads is an empty list"),
    "a misspelled field": Case(lambda c: c.set("TheDiet", rawIsWort=1.0), "TheDiet.rawIsWort is not a field of Diet"),
    "a key written twice": Case(
        lambda c: c.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.0, "rawIsWorth": 2.0'), "TheDiet.rawIsWorth is written twice"
    ),
    "an unknown class": Case(lambda c: c.edit(NEEDS, '"dragon:Diet"', '"dragon:Dyet"'), "only definitions and systems are written in data"),
    "a component in the data": Case(
        lambda c: c.edit(NEEDS, '"@type": "dragon:Diet"', '"@type": "dragon:Needs"'), "only definitions and systems"
    ),
    "an id without its prefix": Case(
        lambda c: c.edit(NEEDS, '"@id": "dragon:TheDiet"', '"@id": "TheDiet"'), "needs an @id written dragon:Name"
    ),
    "a class that there isn't": Case(
        lambda c: c.set("System_Live", reads=["dragon:Wings"]), "System_Live.reads[0] must name a class of the schema"
    ),
    "the same class twice": Case(lambda c: c.set("System_Live", reads=["dragon:Body", "dragon:Body"]), "names Body a second time"),
    "an entry declared twice": Case(lambda c: c.twin("System_Live", "System_Live"), "System_Live is declared twice"),
}

VOCABULARY = {
    "no comment": Case(lambda c: c.append(STATE, "dragon:Tail a owl:Class ; rdfs:subClassOf dragon:Part ."), "Tail has no rdfs:comment"),
    "an annotation that there isn't": Case(
        lambda c: c.edit(STATE, "dragon:writersBecause", "dragon:writersBecuase"), "writersBecuase is used in schema"
    ),
    "no kind of anything": Case(
        lambda c: c.append(STATE, 'dragon:Odd a owl:Class ; rdfs:comment "Odd." .'), "class Odd is no kind of", "check_roots"
    ),
    "both fixed and changing": Case(
        lambda c: c.edit(STATE, "dragon:Needs a owl:Class ;", "dragon:Needs a owl:Class ; rdfs:subClassOf dragon:Definition ;"),
        "class Needs is both a Component and a Definition",
        "check_roots",
    ),
    "a number without a unit": Case(
        lambda c: c.edit(SCHEMA, 'dragon:unit dragon:Share ; dragon:moreMeans "it takes', 'dragon:moreMeans "it takes'),
        "bellyHolds holds a number, so it needs a dragon:unit",
        "check_numbers",
    ),
    "a number that doesn't say what more means": Case(
        lambda c: c.edit(SCHEMA, '; dragon:moreMeans "it takes more animals to fill a dragon"', ""),
        "bellyHolds holds a number, so it must say in dragon:moreMeans",
        "check_numbers",
    ),
    "a number without a range": Case(
        lambda c: c.edit(SHAPES, "sh:datatype xsd:double ; sh:minInclusive 0.1 ; sh:maxInclusive 600.0", "sh:datatype xsd:double"),
        "Diet.fullBellyMinutes needs sh:minInclusive and sh:maxInclusive",
        "check_ranges",
    ),
    "a range beyond its unit": Case(
        lambda c: c.edit(SHAPES, "sh:minInclusive 0.001 ; sh:maxInclusive 0.5", "sh:minInclusive 0.001 ; sh:maxInclusive 1.5"),
        "Share is never above 1",
        "check_ranges",
    ),
    "an open shape": Case(lambda c: c.edit(SHAPES, "sh:closed true", "sh:closed false"), "the shape of Diet must be sh:closed"),
    "a field that no shape has": Case(
        lambda c: c.edit(SHAPES, "sh:path dragon:rawIsWorth ; sh:datatype", "sh:path dragon:burntIsWorth ; sh:datatype"),
        "Diet.rawIsWorth is in the schema but not in its shape",
    ),
    "another type in the shape": Case(
        lambda c: c.edit(
            SHAPES, "sh:path dragon:rawIsWorth ; sh:datatype xsd:double", "sh:path dragon:rawIsWorth ; sh:datatype xsd:integer"
        ),
        "Diet.rawIsWorth is a integer in its shape but not in the schema",
    ),
    "a field that isn't listed": Case(
        lambda c: c.edit(SCHEMA, "dragon:fields ( dragon:fullBellyMinutes", "dragon:fields ("), "Diet must list fullBellyMinutes"
    ),
    "choices written in a shape": Case(
        lambda c: c.edit(SHAPES, "sh:path dragon:rawIsWorth ;", "sh:path dragon:rawIsWorth ; sh:in ( 1.0 ) ;"),
        "writes its own choices with sh:in",
    ),
    "a rule that nothing holds": Case(
        lambda c: c.append(
            RULES,
            'dragon:Game99 a dragon:Rule ; dragon:group dragon:Game ; dragon:number 99 ; dragon:statement "X." ; dragon:enforcedBy "Check" .',
        ),
        "rule Game 99 says a Check holds it, but none names it",
    ),
    "a rule with a test that there isn't": Case(
        lambda c: c.edit(RULES, "::every_system_does_what_it_says", "::every_system_is_nice"),
        "every_system_is_nice, but there is no such test",
    ),
    "a rule with a test that is ignored": Case(
        lambda c: c.edit(
            "crates/sim/src/contract.rs", "fn every_system_does_what_it_says", "#[ignore]\n    fn every_system_does_what_it_says"
        ),
        "every_system_does_what_it_says, but that test is ignored",
    ),
    "a rule with a test in a comment": Case(
        lambda c: c.edit(
            "crates/sim/src/contract.rs",
            "#[test]\n    fn every_system_does_what_it_says",
            "// #[test]\n    fn every_system_does_what_it_says",
        ),
        "every_system_does_what_it_says, but there is no such test",
    ),
    "a rule for nothing": Case(
        lambda c: c.edit(SHAPES, "sh:targetClass dragon:Diet ;\n    dragon:enforces dragon:Game1", "dragon:enforces dragon:Game1"),
        "ToastingPaysRule holds a rule but has no sh:targetClass",
    ),
    "one name for two things": Case(
        lambda c: c.append(SCHEMA, 'dragon:walkSpeed rdfs:comment "How a dragon walks." .'), "walkSpeed is described twice"
    ),
    "a whole number below nothing": Case(
        lambda c: (
            c.edit(
                "ontology/schema/dragon/fire.ttl",
                "rdfs:range xsd:integer ;\n    dragon:unit dragon:Ticks",
                "rdfs:range xsd:integer ;\n    dragon:unit dragon:Points",
            ),
            c.edit(
                "ontology/shapes/dragon/fire.ttl",
                "sh:datatype xsd:integer ; sh:minInclusive 1 ",
                "sh:datatype xsd:integer ; sh:minInclusive -5 ",
            ),
        ),
        "is a whole number, and those are never below 0 in Rust",
        "check_ranges",
    ),
    "a default beyond the range": Case(
        lambda c: c.edit(SCHEMA, 'dragon:moreMeans "it takes', 'dragon:defaultsTo 0.9 ; dragon:moreMeans "it takes'),
        "bellyHolds can't default to 0.9",
    ),
    "a shape for a rule that there isn't": Case(
        lambda c: c.edit(SHAPES, "dragon:enforces dragon:Game1", "dragon:enforces dragon:Game98"), "enforces Game 98, which is not a rule"
    ),
}

ENTRIES = {
    "a missing field": Case(lambda c: c.set("TheDiet", rawIsWorth=None), "TheDiet.rawIsWorth"),
    "a wrong name": Case(lambda c: c.edit(NEEDS, "dragon:TheDiet", "dragon:Diet_Usual"), "must be named dragon:TheDiet"),
    "two of what there is once": Case(lambda c: c.twin("TheDiet", "TheDiet2"), "there must be exactly one Diet, and there are 2"),
    "a retired name": Case(
        lambda c: c.append("ontology/retired.txt", "System_Live"), "System_Live was retired, so its name can't be used again"
    ),
    "raw meat that is worth more": Case(
        lambda c: c.set("TheDiet", rawIsWorth=1.6), "Toasted meat is worth more than raw meat", "ToastingPaysRule"
    ),
    "wildfire": Case(lambda c: c.set("TheFireSpread", creepChance=0.6), "Fire goes on by itself only a little", "FireStopsRule"),
    "help that ends before it begins": Case(
        lambda c: c.set("TheFireBreath", helpsFullyWithin=0.5), "helpsFullyWithin is less than helpsWithin"
    ),
    "a place that there isn't": Case(
        lambda c: c.set("TheNewDragon", appearsAt="dragon:Place_Moon"), "appearsAt names Place_Moon, which there isn't"
    ),
    "not a place at all": Case(
        lambda c: c.set("TheNewDragon", appearsAt="dragon:TheDiet"), "names TheDiet, which is a Diet and not a Place"
    ),
    "a table with a gap": Case(
        lambda c: c.set("TheFireSpread", groundBurns={"Grass": 1.0}), "TheFireSpread.groundBurns has no value for Moss"
    ),
    "a table with too much": Case(
        lambda c: c.edit("ontology/data/dragon/fire.jsonld", '"Grass": 1.0', '"Grass": 1.0, "Lava": 1.0'),
        "groundBurns.Lava is not one of Grass",
    ),
    "starving": Case(lambda c: c.set("TheDiet", starvingStrength=0.05), "a dragon must still get its strength back", "NobodyStarvesRule"),
    "an exclusive system that says what it reads": Case(
        lambda c: c.set("System_Live", exclusiveBecause="It would like to."), "An exclusive system can't say what it touches"
    ),
    "an exclusive system that says what it uses": Case(
        lambda c: c.set("System_Obey", uses=["dragon:Weather"]), "An exclusive system can't say what it touches"
    ),
}

WORLD = {
    "a component that nobody has": Case(
        lambda c: c.edit(STATE, " dragon:Needs dragon:Thirst", " dragon:Thirst"), "no entity has the component Needs"
    ),
    "written by hand without a reason": Case(
        lambda c: c.edit(STATE, '    dragon:because "It is only an id." ;\n', ""), "Id is written by hand, so it needs dragon:because"
    ),
    "two systems at one place": Case(lambda c: c.set("System_Live", order=1), "have the same order, 1"),
    "numbers that the game doesn't get": Case(lambda c: c.set("System_Live", uses=["dragon:Body"]), "uses Body, which is not a definition"),
    "read and written": Case(lambda c: c.set("System_Live", reads=["dragon:Needs"]), "lists Needs as read and written"),
    "changing what is not state": Case(lambda c: c.set("System_Live", writes=["dragon:Diet"]), "writes Diet, which is not a component"),
    "two writers without a reason": Case(
        lambda c: c.edit(STATE, '    dragon:writersBecause "Time uses them up, a meal fills them, and effects can do both." ;\n', ""),
        "all change Needs, so it must say why",
        "check_writers",
    ),
    "a reason for nothing": Case(
        lambda c: c.set("System_Endure", writes=["dragon:Body", "dragon:Effects", "dragon:Fighter", "dragon:Needs"]),
        "BreathReserve explains why several systems",
        "check_writers",
    ),
    "state that nothing touches": Case(
        lambda c: c.edit(STATE, "dragon:usedBesides", "dragon:because"), "no system touches Pilot", "check_writers"
    ),
}

GAME = {
    "animals that run before they look": Case(
        lambda c: c.edit("ontology/data/temperaments.jsonld", '"noticeMetres": 230.0', '"noticeMetres": 50.0'),
        "Animals look up before they run",
        "FearsRule",
    ),
    "animals that trot faster than they run": Case(
        lambda c: c.edit("ontology/data/temperaments.jsonld", '"trotSpeed": 2.4', '"trotSpeed": 9.9'),
        "trot slower than they run",
        "PacesRule",
    ),
    "young ones that walk faster than they run": Case(
        lambda c: c.edit("ontology/data/creatures/sheep.jsonld", '"runsFaster": 0.94', '"runsFaster": 0.1'),
        "walks faster than it runs as Young",
        "check_creatures",
    ),
    "a creature that can't climb where it lives": Case(
        lambda c: c.set("Habitat_OpenGrass", steepestSlope=44.0),
        "likes ground of up to 44 degrees, but climbs only 37",
        "check_creatures",
    ),
    "a hunt that flickers": Case(lambda c: c.set("TheHunting", seesWithin=0.8), "A hunt must not end where it could begin"),
    "a wind that moves dragons": Case(
        lambda c: c.set("System_Fly", uses=["dragon:Diet", "dragon:Weather"]),
        "changes Body and uses Weather, but no wind moves a dragon",
        "check_air_moves_nobody",
    ),
    "a region beyond the map": Case(
        lambda c: c.edit(REGIONS, '"areaEast": 2600.0', '"areaEast": 3900.0'),
        "Region_East goes 224 m beyond the edge of the map",
        "check_regions",
    ),
    "a region without room": Case(
        lambda c: c.edit("ontology/data/creatures/sheep.jsonld", '"roamMetres": 50.0', '"roamMetres": 400.0'),
        "Region_Plateau is too small for sheep, which roam 400 m",
        "check_regions",
    ),
    "a creature twice in a region": Case(
        lambda c: c.edit(REGIONS, '"dragon:Creature_Deer", "density": 0.05', '"dragon:Creature_Sheep", "density": 0.05'),
        "has sheep twice",
        "check_regions",
    ),
    "a herd of nobody": Case(
        lambda c: c.edit("ontology/data/creatures/deer.jsonld", '"fewestTogether": 4', '"fewestTogether": 0'),
        "Creature_Deer can have herds without animals",
        "check_regions",
    ),
    "young ones without a female": Case(
        lambda c: c.edit("ontology/data/creatures/sheep.jsonld", '"fewestTogether": 6', '"fewestTogether": 0'),
        "has young ones, but not always a female that they could stay with",
        "check_regions",
    ),
    "a herd upside down": Case(
        lambda c: c.edit("ontology/data/creatures/sheep.jsonld", '"mostTogether": 12', '"mostTogether": 2'),
        "no larger than the largest one",
        "HerdSizeRule",
    ),
    "a habitat that is nowhere": Case(
        lambda c: c.set("Habitat_OpenGrass", leastTrees=0.5), "There has to be ground between the least and the most", "HabitatRule"
    ),
    "a habitat that is nowhere, next to what counts otherwise": Case(
        lambda c: c.set("Habitat_WoodEdge", gentlestSlope=40.0, steepestSlope=None),
        "has no ground between gentlestSlope 40",
        "check_regions",
    ),
    "a creature that is gone": Case(
        lambda c: c.append("ontology/creature-numbers.txt", "7 Creature_Cow"), "Creature_Cow is gone", "check_fixed_numbers"
    ),
    "an effect that is gone": Case(
        lambda c: c.append("ontology/effect-numbers.txt", "99 Effect_Curse"), "Effect_Curse is gone", "check_fixed_numbers"
    ),
    "two creatures of one name": Case(
        lambda c: c.set("Creature_Deer", creatureName="sheep"), "has the same creatureName as Creature_Sheep", "check_creatures"
    ),
    "two creatures in one file": Case(
        lambda c: c.twin("Creature_Deer", "Creature_Elk", creatureName="elk"),
        "a file of its own, data/creatures/elk.jsonld",
        "check_creatures",
    ),
    "a form twice": Case(
        lambda c: c.edit("ontology/data/creatures/sheep.jsonld", '"form": "Female"', '"form": "Male"'),
        "has the form Male twice",
        "check_creatures",
    ),
    "a system that favours the player": Case(
        lambda c: (c.set("System_Live", onlyWith=["dragon:Pilot"]), c.edit(STATE, USED_BESIDES, "")),
        "onlyWith Pilot, but dragons are all alike to a system",
        "check_no_system_knows_the_player",
    ),
    "a dive that is slower than flying": Case(
        lambda c: c.set("TheFlightFeel", diveSpeed=8.0), "a dive faster than level flight", "FlightSpeedsRule"
    ),
    "trees with other numbers": Case(
        lambda c: c.set("Scenery_PineOld1", tileNumber=1),
        "Scenery_PineOld1 has the tileNumber 1, but its place in the list is 0",
        "check_scenery_numbers",
    ),
    "trees that change places": Case(
        lambda c: c.edit("ontology/tile-numbers.txt", "0 Scenery_PineOld1", "0 Scenery_Boulder0"),
        "the files of the island know number 0 Scenery_Boulder0, but now it is 0 Scenery_PineOld1",
        "check_scenery_numbers",
    ),
    "a tree that is gone": Case(
        lambda c: c.append("ontology/tile-numbers.txt", "98 Scenery_Oak"), "but now it is nothing", "check_scenery_numbers"
    ),
    "help for a key that others don't have": Case(
        lambda c: c.set("HelpLine_Hour", helpsDevelopers=None), "HelpLine_Hour tells everyone about g", "check_testing_stays_out"
    ),
    "help for keys in another form": Case(
        lambda c: c.set("HelpLine_Opponent", aboutKeys="O/L", helpsDevelopers=None),
        "HelpLine_Opponent tells everyone about l",
        "check_testing_stays_out",
    ),
    "help for a key in small letters and two words": Case(
        lambda c: c.set("HelpLine_Tune", aboutKeys="page up", helpsDevelopers=None),
        "tells everyone about pageup",
        "check_testing_stays_out",
    ),
    "orders under another name": Case(
        lambda c: c.append("crates/client/src/link.rs", "type Wish = protocol::Command;"),
        "which hides what it sends",
        "check_testing_stays_out",
    ),
    "an order for testing with spaces in it": Case(
        lambda c: c.edit("crates/client/src/main.rs", "Command::Drop", "Command :: Duel(None)"),
        "main.rs sends Command::Duel, which is only for testing",
        "check_testing_stays_out",
    ),
    "tools for developers behind a comment": Case(
        lambda c: c.edit(
            "crates/client/src/main.rs", '#[cfg(feature = "developer")]\nmod developer;', '// #[cfg(feature = "developer")]\nmod developer;'
        ),
        "must have `mod developer` behind",
        "check_testing_stays_out",
    ),
    "a camera in front of the dragon": Case(lambda c: c.set("TheCameraFeel", rushCloses=14.0), "never past the dragon", "RushClosesRule"),
    "a dragon that sinks before it begins to": Case(
        lambda c: c.set("TheFlightFeel", sagsFully=99.0), "begins to sink before it sinks fully", "FlightSpeedsRule"
    ),
    "a dragon that is slow before it gets ready to land": Case(
        lambda c: c.set("TheFlightFeel", slowsFully=9.5), "gets ready to land before it is slow", "FlightFadesRule"
    ),
    "a dragon that flies a curve before it begins to": Case(
        lambda c: c.set("TheFlightFeel", curvesFully=2.0), "begins before it is complete", "FlightFadesRule"
    ),
    "a dragon that flies off before it begins to": Case(
        lambda c: c.set("TheSteering", fliesOffFully=4.0), "each number with From is less than the one with Fully", "SteeringFadesRule"
    ),
    "a reason that belongs to something else": Case(
        lambda c: c.append(
            "crates/client/src/hints.rs", "// fixed: a colour\n#[allow(dead_code)] const A: f32 = 9.9;\nfn b() -> f32 {\n    8.8\n}"
        ),
        "has the number 8.8",
        "check_loose_numbers",
    ),
    "orders without their name": Case(
        lambda c: c.append("crates/client/src/link.rs", "use protocol::Command::*;"), "which hides what it sends", "check_testing_stays_out"
    ),
    "a wingbeat that goes back": Case(
        lambda c: c.edit("ontology/data/dragon/poses.jsonld", '"at": 0.58', '"at": 0.38'), "TheWingbeat goes from 0.44 back to 0.38"
    ),
    "a wingbeat of two moments": Case(
        lambda c: c.set("TheWingbeat", moments=[{"at": 0.0, "wings": {}}, {"at": 0.5, "wings": {}}]), "TheWingbeat.moments"
    ),
    "plants that are larger than the largest": Case(lambda c: c.set("Plant_Fern", leastScale=3.0), "leastScale is at most mostScale"),
    "an ability that works and is still planned": Case(
        lambda c: c.set("Ability_Bite", planned="Teeth."), "main.rs already does something for it", "check_abilities"
    ),
    "an ability that is only talked about": Case(
        lambda c: c.edit("crates/client/src/main.rs", "AbilityName::Dodge if down && self.flies => self.dodge.press(),", ""),
        "Ability_Dodge does nothing in the client's main.rs",
        "check_abilities",
    ),
    "one ability in two slots": Case(
        lambda c: c.set("HotbarSlot_Eighth", holds="Bite"), "HotbarSlot_Eighth and HotbarSlot_First both hold Bite", "check_abilities"
    ),
    "an ability that nobody can use": Case(
        lambda c: c.set("HotbarSlot_Third", holds=None), "Ability_Dodge is in no slot, so nobody can use it", "check_abilities"
    ),
    "a slot on a key that does something": Case(
        lambda c: c.set("HotbarSlot_Third", slotKey="KeyE"), "HotbarSlot_Third and KeyBinding_Use both use KeyE", "check_keys"
    ),
    "two slots on one key": Case(
        lambda c: c.set("HotbarSlot_Third", slotKey="KeyR"), "HotbarSlot_Fourth and HotbarSlot_Third both use KeyR", "check_keys"
    ),
    "someone who can always dodge": Case(lambda c: c.set("TheDodging", dodgeAgain=0.7), "Nobody is safe all the time", "DodgePauseRule"),
    "a crash that kills": Case(lambda c: c.set("TheCrashHarm", crashLeaves=0.0), "never takes the last of its health", "CrashLeavesRule"),
    "a crash that hurts before it begins": Case(
        lambda c: c.set("TheCrashHarm", crashBegins=21.0), "A crash begins to hurt before it does its full damage", "CrashRangeRule"
    ),
    "a tumble that does not hurt": Case(
        lambda c: c.set("TheCrashHarm", crashTumbles=4.0), "loses hold of itself in a crash is hurt too", "TumblesHurtRule"
    ),
    "a worse crash that is over sooner": Case(
        lambda c: c.set("TheCrashing", limpShortest=5.0), "A worse crash is not over sooner", "WorseCrashRule"
    ),
    "fish that fear whoever is still": Case(
        lambda c: c.set("Swimming_ShyShoal", fishStill=30.0), "come closer than one that moves", "FishStillRule"
    ),
    "fish upside down": Case(lambda c: c.set("Fish_Trout", shortest=0.9), "no longer than the largest", "FishLengthRule"),
    "water that is nowhere": Case(
        lambda c: c.set("FishWater_ClearWater", shallowestWater=9.0),
        "has no water between shallowestWater 9 and deepestWater 8",
        "check_regions",
    ),
    "a region where nobody lives": Case(lambda c: c.set("Region_Lake", regionShoals=None), "has nobody who lives there", "check_regions"),
    "a key that does two things": Case(
        lambda c: c.set("KeyBinding_Use", keys=["KeyW"]), "KeyBinding_Ahead both use KeyW, in the same situation", "check_keys"
    ),
    "an action without a key": Case(lambda c: c.remove("KeyBinding_Mute"), "nothing in the data has a key for Mute", "check_keys"),
    "a key for testing that everyone gets": Case(
        lambda c: c.set("KeyBinding_Older", forDevelopers=None),
        "KeyBinding_Older does Older, so it needs forDevelopers",
        "check_testing_stays_out",
    ),
    "an order for testing that everyone could send": Case(
        lambda c: c.edit("crates/client/src/main.rs", "Command::Drop", "Command::SetMass(5.0)"),
        "crates/client/src/main.rs sends Command::SetMass, which is only for testing",
        "check_testing_stays_out",
    ),
    "tools for developers in every build": Case(
        lambda c: c.edit("crates/client/src/main.rs", '#[cfg(feature = "developer")]\nmod developer;', "mod developer;"),
        "must have `mod developer` behind",
        "check_testing_stays_out",
    ),
    "a symbol that is gone before it fades": Case(lambda c: c.set("TheHerdMark", markFades=200.0), "A symbol fades before it is gone"),
    "a system that knows its targets": Case(
        lambda c: c.set("System_Live", uses=["dragon:Diet", "dragon:BalanceTarget"]),
        "uses BalanceTarget, which is not a definition that the simulation gets",
    ),
    "a style beyond its trait": Case(
        lambda c: c.edit("ontology/data/dragon/styles.jsonld", '"trait": "Girth", "valueFrom": -', '"trait": "Girth", "valueFrom": -9'),
        "sets Girth to -9",
        "check_styles",
    ),
    "a style that sets something twice": Case(
        lambda c: c.edit("ontology/data/dragon/styles.jsonld", '{"trait": "Chest"', '{"trait": "Girth"'),
        "sets Girth twice",
        "check_styles",
    ),
    "styles that chance never takes": Case(
        lambda c: c.set("StyleGroup_Layout", styles=[{"styleName": "any", "often": 0.0}]),
        "has no style that chance could take",
        "check_styles",
    ),
    "a trait out of order": Case(lambda c: c.set("Trait_Girth", traitUsual=5.0), "between its least and its most", "TraitOrderRule"),
    "a system that looks at looks": Case(
        lambda c: (
            c.edit("ontology/data/systems.jsonld", '"dragon:Body"', '"dragon:Appearance"'),
            c.edit("ontology/schema/state.ttl", 'dragon:usedBesides "A new dragon gets it', 'dragon:planned "A new dragon gets it'),
        ),
        "but a look is only a look",
        "check_looks_are_only_looks",
    ),
    "a target that nothing can meet": Case(
        lambda c: c.set("BalanceTarget_RegrowMinutes", least=30.0), "The least that is right is at most the most", "TargetRangeRule"
    ),
}


def burning(**fields: object) -> Callable[[Copy], object]:
    """Changes what fire leaves on somebody."""
    return lambda c: c.set("Effect_Burning", **fields)


def another(**fields: object) -> Callable[[Copy], object]:
    """A second effect, which fire gives too and which one can see."""

    def add(c: Copy) -> None:
        plain = {"overTime": None, "endsWhen": None, "makes": None}
        c.twin("Effect_Burning", "Effect_Other")
        c.set("Effect_Other", **{**plain, **fields})
        c.twin("EffectLook_Burning", "EffectLook_Other", looksOf="dragon:Effect_Other")
        c.set("TheFireHarm", fireGives=[{"effect": f"dragon:Effect_{name}", "power": 1.0} for name in ("Burning", "Other")])

    return add


def reacts(**fields: object) -> Callable[[Copy], object]:
    """Flames that do something when somebody bites whoever burns."""
    usual = {"whenSuffers": ["Bites"], "otherGets": [{"effect": "dragon:Effect_Burning", "power": 1.0}]}
    return burning(reactions=[{key: value for key, value in {**usual, **fields}.items() if value}], reactsAgainSeconds=2.0)


EFFECTS = {
    "one that adds up without an end": Case(
        burning(again="AddsUp"), "must say in atMost how much of it there can be, exactly if it adds up", "check_effects_end"
    ),
    "one that has a most and never adds up": Case(burning(atMost=3.0), "exactly if it adds up", "check_effects_end"),
    "one that is never full": Case(
        another(whenFull=["dragon:Effect_Burning"]), "Effect_Other is never full, because it doesn't add up", "check_effects_end"
    ),
    "one that hurts whoever gave up": Case(
        burning(endsWhen=[{"motion": ["Water"]}]), "takes health, so it must end when somebody is Beaten", "check_effects_end"
    ),
    "one that hurts whoever gave up on land": Case(
        burning(endsWhen=[{"is": ["Beaten"], "motion": ["Water"]}]), "whatever else is true", "check_effects_end"
    ),
    "one that wins a fight alone": Case(
        burning(lastsSeconds=40.0), "alone takes 100 points of health, and 60 is the most", "check_effects_end"
    ),
    "one that brings itself back": Case(
        burning(atEnd=["dragon:Effect_Burning"]), "brings itself back, so it would never end", "check_effects_end"
    ),
    "two that bring each other back": Case(
        lambda c: (another(atEnd=["dragon:Effect_Burning"])(c), c.set("Effect_Burning", atEnd=["dragon:Effect_Other"])),
        "Effect_Other brings itself back",
        "check_effects_end",
    ),
    "one against something that isn't there": Case(
        another(clears=["Beaten"]), "Effect_Other is against Beaten, which no effect makes", "check_effects_fit_together"
    ),
    "a question that is always answered with no": Case(
        burning(makes=None, endsWhen=[{"is": ["Beaten"]}, {"isNot": ["Burning"]}]),
        "asks for Burning, which nothing makes",
        "check_effects_fit_together",
    ),
    "two that are both stronger": Case(
        lambda c: (another(makes=["Burning"], keepsOff=["Burning"])(c), c.set("Effect_Burning", clears=["Burning"])),
        "Effect_Burning takes away Effect_Other, which keeps it off",
        "check_effects_fit_together",
    ),
    "one that changes the same thing twice": Case(
        burning(changes=[{"what": "Thirst", "times": 2.0}, {"what": "Thirst", "times": 1.5}]),
        "changes Thirst twice",
        "check_effects_fit_together",
    ),
    "one that nothing gives": Case(
        lambda c: c.set("TheFireHarm", fireGives=None), "Effect_Burning is given by nothing", "check_effects_are_given_and_seen"
    ),
    "one that nobody can see": Case(
        lambda c: c.remove("EffectLook_Burning"), "Effect_Burning has 0 looks", "check_effects_are_given_and_seen"
    ),
    "one that stops what no system asks for": Case(
        lambda c: c.edit("ontology/schema/effects.ttl", '"Fire" "Jaws"', '"Sight" "Fire" "Jaws"'),
        "no system asks for stops(Act::Sight)",
        "check_effects_are_asked_for",
    ),
    "a system that asks for an effect": Case(
        lambda c: c.append(ENDURE, "fn burns(one: &Effects) -> bool {\n    one.shown().iter().any(|one| one.which == 0)\n}"),
        "endure.rs looks into Effects with `.which ==`",
        "check_effects_are_asked_for",
    ),
    "a limit that is missing": Case(lambda c: c.remove("Limit_Thirst"), "Thirst"),
    "a look that shows nothing": Case(
        lambda c: c.set("EffectLook_Burning", shownAs=None),
        "shows nothing: it needs shownAs, a symbol, or both",
        "check_effects_are_given_and_seen",
    ),
    "a symbol without words": Case(
        lambda c: c.set("EffectLook_Bleeding", caption=None),
        "needs a caption exactly if it has a symbol",
        "check_effects_are_given_and_seen",
    ),
    "a reaction to what an effect can do": Case(
        reacts(whenSuffers=["Bites", "Kindles"]), "reacts to Deed_Kindles, which an effect can bring about by itself", "check_reactions"
    ),
    "a reaction without a rest": Case(
        lambda c: (reacts()(c), c.set("Effect_Burning", reactsAgainSeconds=None)),
        "must say in reactsAgainSeconds how long it rests",
        "check_reactions",
    ),
    "a rest from nothing": Case(burning(reactsAgainSeconds=2.0), "exactly if it has reactions", "check_reactions"),
    "a reaction to nothing": Case(reacts(whenSuffers=None), "has a reaction that does nothing", "check_reactions"),
    "a reaction without a gift": Case(reacts(otherGets=None), "has a reaction that does nothing", "check_reactions"),
    "a reaction to what nobody suffers": Case(
        reacts(whenSuffers=["Roars"]), "reacts to Deed_Roars with another dragon, and nobody does that to one", "check_reactions"
    ),
    "a gift for an animal": Case(
        reacts(whenSuffers=None, whenDoes=["Eats"]),
        "reacts to Deed_Eats with another dragon, and nobody does that to one",
        "check_reactions",
    ),
}

CODE = {
    "a loose number": Case(
        lambda c: c.edit(LIVE, "let work = 1.0 +", "let work = 1.37 +"),
        "has the number 1.37: put it in ontology/data",
        "check_loose_numbers",
    ),
    "a loose number in another form": Case(
        lambda c: c.edit(LIVE, "let work = 1.0 +", "let work = 3e-2 +"), "has the number 3e-2", "check_loose_numbers"
    ),
    "a loose number with its type": Case(
        lambda c: c.edit(LIVE, "let work = 1.0 +", "let work = 7_f32 +"), "has the number 7", "check_loose_numbers"
    ),
    "a reason for all arms": Case(
        lambda c: c.append(
            LIVE,
            "fn more(on: bool) -> f32 {\n    // fixed: only the line below\n    let much = match on {\n        true => 3.6,\n        _ => 0.0,\n    };\n    much\n}",
        ),
        "has the number 3.6",
        "check_loose_numbers",
    ),
    "a reason for a whole block": Case(
        lambda c: c.append(
            LIVE, "fn more(on: bool) -> f32 {\n    // fixed: only the line below\n    if on {\n        return 3.7;\n    }\n    0.0\n}"
        ),
        "has the number 3.7",
        "check_loose_numbers",
    ),
    "a loose number after a test": Case(
        lambda c: c.append(LIVE, "#[cfg(test)]\nmod early {\n    const FINE: f32 = 9.9;\n}\nconst LOOSE: f32 = 8.8;"),
        "has the number 8.8",
        "check_loose_numbers",
    ),
    "code that names a creature": Case(
        lambda c: c.append(LIVE, 'fn is_it(name: &str) -> bool {\n    name == "sheep"\n}'),
        "names Creature_Sheep",
        "check_no_creature_by_name",
    ),
    "a type that is called like a creature": Case(
        lambda c: c.append("crates/rig/src/hoofed.rs", "struct DeerRig;"), "names Creature_Deer", "check_no_creature_by_name"
    ),
    "a system that could reach another": Case(
        lambda c: c.edit(LIVE, "use bevy_ecs::prelude::*;", "use bevy_ecs::prelude::*;\nuse super::*;"),
        "says `super`",
        "check_system_files",
    ),
    "a system that something else runs": Case(
        lambda c: c.append("crates/sim/src/needs.rs", "fn more() { crate::systems::live::run(); }"),
        "needs.rs names systems::live, but only the schedule runs systems",
        "check_system_files",
    ),
    "a window by another name": Case(
        lambda c: c.append(
            "crates/world/Cargo.toml", '[target."cfg(windows)".dependencies]\nscreen = { package = "winit", version = "1" }'
        ),
        "crates/world needs winit",
        "check_sim_stands_alone",
    ),
    "a field that is only a word elsewhere": Case(
        lambda c: c.edit(LIVE, "diet.fire_dries", "fire_dries()"), "nothing in the code reads Diet.fireDries", "check_nothing_is_unused"
    ),
    "a system without a file": Case(lambda c: (c.root / LIVE).unlink(), "live.rs, but there is no such file", "check_system_files"),
    "a file without a system": Case(
        lambda c: c.append("crates/sim/src/systems/sleep.rs", "pub(crate) fn run() {}"),
        "sleep.rs is in the folder of the systems, but no system",
        "check_system_files",
    ),
    "a system without run": Case(
        lambda c: c.edit(LIVE, "pub(crate) fn run", "pub(crate) fn runs"), "so it needs a `pub(crate) fn run`", "check_system_files"
    ),
    "a system that calls another": Case(
        lambda c: c.append(LIVE, "fn more() { crate::systems::fly::run(); }"),
        "names the system fly. Systems never call each other",
        "check_system_files",
    ),
    "a client that asks the simulation itself": Case(
        lambda c: c.append("crates/client/src/hotbar.rs", "use sim::{Land, Simulation};"),
        "crates/client/src/hotbar.rs uses the simulation, which would run on a server",
        "check_one_door",
    ),
    "a simulation with a window": Case(
        lambda c: c.edit("crates/world/Cargo.toml", "[dependencies]", '[dependencies]\nwinit = "1"'),
        "crates/world needs winit, and sim needs crates/world",
        "check_sim_stands_alone",
    ),
    "a field that nothing reads": Case(
        lambda c: c.edit(LIVE, "diet.fire_dries", "diet.water_dries"), "nothing in the code reads Diet.fireDries", "check_nothing_is_unused"
    ),
}

ALL = {**INPUT, **VOCABULARY, **ENTRIES, **WORLD, **GAME, **EFFECTS, **CODE}


@pytest.mark.parametrize("case", ALL.values(), ids=ALL.keys())
def test_the_build_says_what_is_wrong(case: Case, copy: Copy) -> None:
    case.check(copy)


def older_save(copy: Copy) -> str:
    """As if a save had held one more thing in the last build. Gives the name of the entry with the version."""
    copy.edit("ontology/save-layout.txt", "DragonEntity.Id", "DragonEntity.Mane { length: f32 }\nDragonEntity.Id")
    return real().one("SaveFormat").name


def test_another_layout_of_saves_needs_a_new_version(copy: Copy) -> None:
    name = older_save(copy)
    expected = "a save holds something else than before (DragonEntity.Mane { length: f32 }), so SaveFormat.saveVersion must be more than"
    assert any(expected in problem for problem in copy.problems())
    copy.set(name, saveVersion=real().one("SaveFormat")["saveVersion"] + 1)
    assert not any("a save holds" in problem for problem in copy.problems())


def test_saves_in_another_order_need_a_new_version_too(copy: Copy) -> None:
    path = copy.root / "ontology/save-layout.txt"
    version, one, two, rest = path.read_text(encoding="utf-8").split("\n", 3)
    path.write_text("\n".join([version, two, one, rest]), encoding="utf-8")
    assert any("the same in another order" in problem for problem in copy.problems())


@pytest.mark.parametrize("name", ["save-layout.txt", "tile-numbers.txt", "creature-numbers.txt", "effect-numbers.txt"])
def test_what_the_last_build_left_has_to_be_there(copy: Copy, name: str) -> None:
    (copy.root / "ontology" / name).unlink()
    assert any(f"{name} is missing" in problem for problem in copy.problems())


def test_everything_that_holds_a_rule_is_broken_by_a_case() -> None:
    held = {enforcer.name for enforcer in [*ENFORCERS, *real().shape_enforcers()]}
    # Changing what a save holds has a test of its own.
    assert held - {case.holds for case in ALL.values()} == {"check_save_layout"}


def test_every_check_is_run() -> None:
    run = {check.__name__ for _, checks in cli.STAGES for check in checks}
    assert {name for module in (structure, game, code, sides, effects) for name in vars(module) if name.startswith("check_")} == run


@pytest.mark.parametrize("broken", ["{", '{"@context": "elsewhere", "@graph": []}'])
def test_a_file_that_is_no_data_at_all_is_named(copy: Copy, broken: str) -> None:
    (copy.root / NEEDS).write_text(broken, encoding="utf-8")
    with pytest.raises(OntologyError, match="needs.jsonld"):
        load(copy.root)


def test_tests_may_have_any_number(copy: Copy) -> None:
    copy.append(
        LIVE,
        "#[cfg(test)]\nfn wide(size: [f32; 2]) -> f32 {\n    size[0] * 9.7\n}\nstruct Pen;\nimpl Pen {\n    #[cfg(test)]\n    fn long() -> f32 {\n        9.6\n    }\n}",
    )
    assert not [problem for problem in copy.problems() if "has the number" in problem]


def test_a_field_may_be_read_in_a_pattern(copy: Copy) -> None:
    copy.edit(LIVE, "diet.fire_dries", "{ let Diet { mut fire_dries, .. } = *diet; fire_dries }")
    assert not [problem for problem in copy.problems() if "fireDries" in problem]


def test_a_number_that_says_why_may_stay(copy: Copy) -> None:
    copy.edit(LIVE, "let work = 1.0 +", "let work = 1.37 + // fixed: a test wants it\n")
    assert not [problem for problem in copy.problems() if "1.37" in problem]


def test_text_and_comments_are_no_code() -> None:
    source = code.Source("x.rs", 'let a = "3.14 // no"; // 2.71\nlet b = \'x\'; /* 1.41 */ let c: &\'static str = r#"9.9"#;')
    assert "3.14" not in source.code and "2.71" not in source.code and "1.41" not in source.code and "9.9" not in source.code
    assert "2.71" in source.comments and "3.14" not in source.comments
    assert "'static str" in source.code and source.code.count("\n") == source.comments.count("\n") == 1


def test_changed_types_change_the_fingerprint(copy: Copy) -> None:
    before = rust.fingerprint(load(copy.root), client=False)
    copy.edit(SCHEMA, "dragon:rawIsWorth a owl:DatatypeProperty ;", "dragon:rawIsWorth a owl:DatatypeProperty ; dragon:precise true ;")
    assert rust.fingerprint(load(copy.root), client=False) != before
    copy.set("TheDiet", rawIsWorth=1.1)
    assert "raw_is_worth: 1.1," in rust.data_file(load(copy.root), client=False)


def test_a_failed_build_writes_nothing(copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    copy.set("TheDiet", rawIsWorth=9.0)
    monkeypatch.setattr(cli, "ROOT", copy.root)
    before = {path: path.read_bytes() for path in copy.root.rglob("*") if path.is_file()}
    assert cli.build(check_only=False) == 1
    assert "nothing was written" in capsys.readouterr().err
    assert before == {path: path.read_bytes() for path in copy.root.rglob("*") if path.is_file()}


def test_what_is_for_tools_stays_out_of_the_game() -> None:
    files = generate(real())
    assert "BalanceTarget" in files[rust.TOOL_DEFS] and "balance_targets" in files[rust.TOOLS]
    for path in (rust.DEFS, rust.GAME, rust.CLIENT_DEFS, rust.CLIENT):
        assert "BalanceTarget" not in files[path] and "balance_targets" not in files[path]

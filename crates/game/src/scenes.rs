//! The scene files as an agent works with them: load, look, change, write back.
use crate::base::shown;
use crate::game::Game;
use crate::host::{Host, known, named, whole};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, json};
use agentengine_scene::{adopt, loaded};
use agentengine_world::World;

impl<G: Game> Host<G> {
    /// `None` if it is no verb for scenes.
    pub fn scene_verb(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
        Some(match verb {
            "scenes" => known(args, verb, &[]).map(|()| self.scenes()),
            "scene" => self.scene(args),
            "scene_outline" => named(args, verb, &["name"]).and_then(|name| {
                let base = self.session.base();
                base.scenes.outline(&base.types, name).map(Value::from).map_err(shown)
            }),
            "where_from" => self.where_from(args),
            "check" => known(args, verb, &["model"]).and_then(|()| self.check(args["model"].as_str())),
            "scene_text" => self.scene_text(args),
            "spawn" => self.spawn(args),
            "reload_scenes" => known(args, verb, &[]).map(|()| match self.session.reload_scenes() {
                Ok(changes) => json!({"errors": [], "changes": changes}),
                Err(faults) => json!({"errors": faults, "changes": ""}),
            }),
            _ => return None,
        })
    }

    fn scenes(&self) -> Value {
        let base = self.session.base();
        let loaded = self.session.world().map(loaded).unwrap_or_default();
        let loaded: Vec<String> = loaded.into_iter().map(|(name, _)| name).collect();
        json!({
            "scenes": base.names::<G>(), "now": self.session.scene(), "loaded": loaded, "prefabs": base.scenes.prefabs().collect::<Vec<_>>(),
        })
    }

    /// Start again in a scene.
    fn scene(&mut self, args: &Value) -> Result<Value> {
        let name = named(args, "scene", &["name", "seed"])?;
        self.session.seed = whole(args, "seed", self.session.seed)?;
        self.session.restart(Some(name))?;
        let entities = self.session.world().map_or(0, |world| world.len());
        Ok(json!({"scene": name, "entities": entities}))
    }

    /// `player/health/now`, or the same as a path of the state: `world/player/health/now`.
    fn where_from(&mut self, args: &Value) -> Result<Value> {
        known(args, "where_from", &["path"])?;
        let path = args["path"].as_str().ok_or_else(|| Fault::new("`where_from` needs a `path`"))?;
        let base = self.session.base();
        let empty = World::with_types((*base.types).clone());
        let world = self.session.world().unwrap_or(&empty);
        let source = base.scenes.where_from(world, path);
        let source = match (source, path.split_once('/')) {
            (Err(fault), Some((_, inner))) => base.scenes.where_from(world, inner).map_err(|_| fault),
            (source, _) => source,
        };
        source.map(|source| source.to_string().into()).map_err(shown)
    }

    /// The files, and whether there is what they name.
    fn check(&self, model: Option<&str>) -> Result<Value> {
        let base = self.session.base();
        if let Some(name) = model {
            return Ok(json!({"model": crate::review::one(base, name)?}));
        }
        let (errors, mut warnings) = crate::absent::mistakes::<G>(base);
        warnings.extend(crate::review::warnings(base));
        Ok(json!({"errors": errors, "warnings": warnings}))
    }

    fn world_mut(&mut self) -> Result<&mut World> {
        self.session.state.game.world_mut().ok_or_else(|| {
            Fault::new("this game does not give its world away")
                .fix("add `fn world_mut(&mut self) -> Option<&mut World> { Some(&mut self.world) }` to `impl Game`")
        })
    }

    /// What lives now, as the file of a scene. `save` writes it, and `adopt` makes other entities a part of it before.
    fn scene_text(&mut self, args: &Value) -> Result<Value> {
        known(args, "scene_text", &["name", "adopt", "save"])?;
        let all = self.session.world().map(loaded).unwrap_or_default();
        let name = match (args["name"].as_str(), &all[..]) {
            (Some(name), _) => name.to_owned(),
            (None, [(only, _)]) => only.clone(),
            (None, []) => return Err(Fault::new("no scene file is loaded").fix("`scenes` lists them")),
            (None, _) => return Err(Fault::new("several scenes are loaded").fix("give the `name` of one")),
        };
        if let Some(entities) = args["adopt"].as_array() {
            let world = self.world_mut()?;
            for entity in entities {
                let label = entity.as_str().unwrap_or_default();
                let found = world.find(label).ok_or_else(|| Fault::new(format!("there is no entity `{label}`")))?;
                adopt(world, found, &name)?;
            }
            self.session.edited();
        }
        let base = self.session.base();
        let world = self.session.world().ok_or_else(|| Fault::new("this game has no world"))?;
        let written = base.scenes.to_text(world, &name).map_err(shown)?;
        let path = format!("assets/{}", written.path);
        if args["save"] == true {
            let file = base.folder.join(&path);
            std::fs::write(&file, &written.text).map_err(|e| Fault::from(e).at(&path, 0))?;
            // So that a later change of the file is compared with this one. Nothing in the world changes.
            self.session.reload_scenes().map_err(|mut faults| faults.swap_remove(0))?;
        }
        Ok(json!({"path": path, "text": written.text, "notes": written.notes, "saved": args["save"] == true}))
    }

    /// An entity from a prefab, to try something out.
    fn spawn(&mut self, args: &Value) -> Result<Value> {
        known(args, "spawn", &["prefab", "name", "changes"])?;
        let prefab = args["prefab"].as_str().ok_or_else(|| {
            Fault::new("`spawn` needs a `prefab`")
                .fix("such as {\"prefab\": \"wolf\", \"name\": \"w\", \"changes\": {\"at\": [0, 0, 3]}}")
        })?;
        let scenes = self.session.base().scenes.clone();
        let name = args["name"].as_str().unwrap_or_default();
        let world = self.world_mut()?;
        let made = match &args["changes"] {
            Value::Null => scenes.spawn(world, prefab, name, ()),
            changes => scenes.spawn(world, prefab, name, changes),
        };
        let label = world.label(made.map_err(shown)?);
        self.session.edited();
        Ok(label.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::session::Session;
    use std::path::Path;

    #[derive(Clone, Reflect, Component)]
    struct Health {
        now: i32,
    }

    #[derive(Clone, Reflect)]
    struct Level {
        world: World,
    }

    impl Game for Level {
        const NAME: &str = "level";
        /// A prefab to make.
        type Command = String;
        fn types(types: &mut Types) {
            types.add::<Health>();
        }
        fn new(start: &mut Start) -> Result<Self> {
            Ok(Self { world: start.load("yard")? })
        }
        fn step(&mut self, step: &mut Step<String>) {
            for prefab in step.commands {
                step.spawn(&mut self.world, prefab, "", Vec3::new(0., 0., 5.));
            }
        }
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
        fn world_mut(&mut self) -> Option<&mut World> {
            Some(&mut self.world)
        }
    }

    const YARD: &str = "
[entities.sun]
sky = { mood = \"dusk\" }
[entities.floor]
mesh = { plane = { size = [8, 8] } }
material = { color = \"#446688\" }
[entities.wolf]
prefab = \"wolf\"
at = { ring = 3, radius = 2 }
";

    fn write(folder: &Path, file: &str, text: &str) {
        let file = folder.join("assets").join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    fn host(folder: &Path) -> Host<Level> {
        write(folder, "scenes/yard.toml", YARD);
        write(folder, "scenes/cave.toml", "[entities.bat]\nprefab = \"wolf\"\n");
        write(folder, "prefabs/wolf.toml", "health = { now = 20 }\nmesh = { ball = {} }\n");
        Host::new(Session::new(1, None, folder.to_owned()).unwrap())
    }
    fn health(host: &Host<Level>, name: &str) -> i32 {
        let world = host.session.world().unwrap();
        world.get::<Health>(world.find(name).unwrap()).unwrap().now
    }
    fn log(host: &Host<Level>, level: &str) -> Vec<String> {
        let events = host.session.log(Tick(0)).into_iter().filter(|(_, event)| event["level"] == level);
        events.map(|(_, event)| event["text"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn a_changed_file_changes_the_world_that_lives() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = host(folder.path());
        assert_eq!(host.session.world().unwrap().len(), 6);
        host.session.step();
        let wolf = |now: i32| write(folder.path(), "prefabs/wolf.toml", &format!("health = {{ now = {now} }}\n"));
        wolf(1234);
        std::thread::sleep(std::time::Duration::from_millis(5));
        host.session.step();
        assert_eq!((health(&host, "wolf-2"), host.session.tick), (1234, Tick(2)));
        assert!(log(&host, "info")[0].contains("20 -> 1234, and the same for 2 more"), "{:?}", log(&host, "info"));
        // After a mistake everything stays, and the fault leads to the line.
        write(folder.path(), "prefabs/wolf.toml", "health = { nwo = 1 }\n");
        host.session.files.scenes_changed = true;
        host.session.step();
        assert_eq!(health(&host, "wolf-2"), 1234);
        let told = log(&host, "error");
        assert!(
            told[1].starts_with("assets/prefabs/wolf.toml:1: ") && told[1].contains("did you mean `now`?"),
            "{told:?}"
        );
        // A recording gets the files that it began with, and the change comes after it.
        wolf(7);
        host.session.record().unwrap();
        host.session.files.scenes_changed = true;
        host.session.step();
        assert_eq!(health(&host, "wolf-1"), 1234);
        assert!(host.session.reload_scenes().is_err());
        host.session.finish().unwrap();
        host.session.step();
        assert_eq!(health(&host, "wolf-1"), 7);
    }

    /// Somebody else makes a part of the scene meanwhile, without a change in a file that is there.
    #[test]
    fn the_running_game_takes_a_new_file_of_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = host(folder.path());
        write(folder.path(), "scenes/yard.toml", &format!("include = [\"props/*\"]\n{YARD}"));
        let look = |host: &mut Host<Level>| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            host.session.step();
            assert_eq!(log(host, "error"), [""; 0]);
            host.session.world().unwrap().len()
        };
        assert_eq!(look(&mut host), 6);
        write(folder.path(), "scenes/props/well.toml", "[entities.well]\nat = [3, 0, 0]\n");
        assert_eq!(look(&mut host), 7);
        assert!(log(&host, "info").last().unwrap().contains("+ well"), "{:?}", log(&host, "info"));
        std::fs::remove_file(folder.path().join("assets/scenes/props/well.toml")).unwrap();
        assert_eq!(look(&mut host), 6);
        assert_eq!(host.session.base().included(), [""; 0]);
    }

    #[test]
    fn commands_make_entities_from_files_and_a_recording_too() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = host(folder.path());
        host.session.send("wolf".into());
        host.session.send("bear".into());
        host.session.step();
        assert_eq!(host.session.world().unwrap().len(), 7);
        assert!(log(&host, "error")[0].contains("bear"), "{:?}", log(&host, "error"));
        let hash = host.session.hash();
        let replay = host.session.recorded().unwrap();
        assert!(agentengine_sim::check::<crate::State<Level>>(&replay).unwrap().difference.is_none());
        let saved = host.session.save();
        host.session.load(&saved).unwrap();
        assert!(log(&host, "warn").iter().all(|text| !text.contains("have changed")));
        // With other files it leads somewhere else, and that is told.
        write(folder.path(), "prefabs/wolf.toml", "health = { now = 21 }\n");
        host.session.restart(None).unwrap();
        host.session.play(replay).unwrap();
        host.session.step();
        assert_ne!(host.session.hash(), hash);
        assert!(log(&host, "info").iter().any(|text| text.contains("have changed since the recording")));
        host.session.load(&saved).unwrap();
        assert!(log(&host, "warn").iter().any(|text| text.contains("have changed since this state was saved")));
    }

    #[test]
    fn an_agent_works_with_the_files() {
        let folder = tempfile::tempdir().unwrap();
        let mut host = host(folder.path());
        let mut ask = |verb: &str, args: Value| host.other(verb, &args).unwrap();
        let all = ask("scenes", json!({})).unwrap();
        assert_eq!(all, json!({"scenes": ["cave", "yard"], "now": null, "loaded": ["yard"], "prefabs": ["wolf"]}));
        assert!(ask("scene_outline", json!({"name": "yard"})).unwrap().as_str().unwrap().contains("wolf-3"));
        let source = ask("where_from", json!({"path": "world/wolf-1/health/now"})).unwrap();
        assert!(source.as_str().unwrap().contains("prefabs/wolf.toml:1"), "{source}");
        ask("spawn", json!({"prefab": "wolf", "name": "alpha", "changes": {"health": {"now": 99}}})).unwrap();
        let written = ask("scene_text", json!({"adopt": ["alpha"], "save": true})).unwrap();
        assert!(written["text"].as_str().unwrap().contains("alpha"), "{written}");
        assert_eq!(ask("reload_scenes", json!({})).unwrap(), json!({"errors": [], "changes": ""}));
        assert_eq!(ask("scene", json!({"name": "cave"})).unwrap()["entities"], 2);
        assert!(ask("scene", json!({"name": "cav"})).unwrap_err().fix.contains("`cave`"));
        assert_eq!(ask("scene", json!({"name": "yard"})).unwrap()["entities"], 7);
        assert_eq!(ask("check", json!({})).unwrap()["errors"], json!([]));
        assert_eq!(health(&host, "alpha"), 99);
    }

    /// Without `start.load` nobody would see the scene that was asked for.
    #[test]
    fn a_scene_that_the_game_does_not_load_is_told() {
        #[derive(Clone, Reflect)]
        struct Deaf {
            world: World,
        }
        impl Game for Deaf {
            const NAME: &str = "deaf";
            type Command = ();
            fn new(start: &mut Start) -> Result<Self> {
                Ok(Self { world: start.world() })
            }
            fn step(&mut self, _: &mut Step<()>) {}
            fn world(&self) -> Option<&World> {
                Some(&self.world)
            }
        }
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "scenes/a.toml", "[entities.one]\nat = [0, 0, 0]\n");
        let start = |scene| Session::<Deaf>::new(1, scene, folder.path().to_owned());
        assert!(start(None).is_ok());
        assert!(start(Some("a")).err().unwrap().fix.contains("start.load"));
    }
}

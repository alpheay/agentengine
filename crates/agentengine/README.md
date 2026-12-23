# agentengine

Every crate of Agent Engine under one name: `agentengine::render` is `agentengine-render`, and so on.
Each is behind a feature of the same name. `remote` and `testkit` are off by default, because a build
for players needs neither.

## A first simulation

The state changes only in `step`, and only by its commands. So a recording of the commands is enough
to compute everything again, on any computer.

```rust
use agentengine::sim::{Clock, Driver, Simulation, StateHash, check};
use agentengine::{Fault, Result, Tick};

struct Counter(u64);

impl Simulation for Counter {
    type Command = u8;
    fn restore(_seed: u64, state: &[u8]) -> Result<Self> {
        let bytes = state.try_into().map_err(|_| Fault::new("a counter has 8 bytes"))?;
        Ok(Self(u64::from_le_bytes(bytes)))
    }
    fn save(&self) -> Vec<u8> {
        self.0.to_le_bytes().into()
    }
    fn step(&mut self, _tick: Tick, commands: &[u8]) {
        self.0 += 1 + commands.iter().map(|c| u64::from(*c)).sum::<u64>();
    }
    fn state_hash(&self) -> u64 {
        let mut hash = StateHash::default();
        hash.word(self.0);
        hash.finish()
    }
    fn write_command(command: &u8, out: &mut Vec<u8>) {
        out.push(*command);
    }
    fn read_command(bytes: &[u8]) -> Result<u8> {
        bytes.first().copied().ok_or_else(|| Fault::new("an empty command"))
    }
}

# fn main() -> Result<()> {
let mut driver = Driver::new(Counter(0), Tick(0), Clock::default());
driver.record(7, 1); // seed 7, a hash after every tick
driver.send(5);
driver.advance(std::time::Duration::from_millis(100), |_world, _tick| { /* publish a snapshot */ });
let replay = driver.finish().expect("it was recording");
assert!(check::<Counter>(&replay)?.difference.is_none());
# Ok(())
# }
```

## A first picture

```rust,no_run
use agentengine::core::{Transform3D, Vec3};
use agentengine::gpu::{Gpu, Graph};
use agentengine::render::library::{Standard, cuboid};
use agentengine::render::{Material, Node, Quality, Renderer, Scene, View};

# fn main() -> agentengine::Result<()> {
let mut scene = Scene::new();
scene.add(Node::from(cuboid(Vec3::ONE)?).material(Material::new(Standard::default())));

let camera = Transform3D { origin: Vec3::new(2., 2., 3.), ..Transform3D::IDENTITY };
let view = View { camera: camera.looking_at(Vec3::ZERO, Vec3::UP).into(), ..View::default() };

let gpu = Gpu::headless()?;
let mut renderer = Renderer::new(&gpu, "shaders", Quality::default())?;
renderer.draw(&gpu, &mut Graph::new(&gpu, 0)?, &scene, &view)?;
let rgba = renderer.read_back(&gpu)?;
# Ok(())
# }
```

`examples/turntable.rs` adds a sky, a sun with shadows, metal, glass and a lens.

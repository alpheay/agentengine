//! The state of the game, what changes it, and one step of it.
use agentengine::Tick;
use agentengine::core::Vec2;
use agentengine::reflect::Reflect;

#[derive(Reflect, Default)]
#[reflect(default)]
pub struct State {
    pub player: Player,
}

/// Slides over the ground until it stands still.
#[derive(Reflect, Default)]
#[reflect(default)]
pub struct Player {
    /// Metres to the right and up.
    pub position: Vec2,
    pub speed: Vec2,
}

#[derive(Reflect)]
pub enum Command {
    /// Gives the player a push.
    Push(Direction),
}

#[derive(Reflect, Clone, Copy)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl State {
    /// Compute one tick, a sixtieth of a second.
    pub fn step(&mut self, commands: &[Command]) {
        let player = &mut self.player;
        for Command::Push(direction) in commands {
            player.speed += match direction {
                Direction::Left => Vec2::new(-5.0, 0.0),
                Direction::Right => Vec2::new(5.0, 0.0),
                Direction::Up => Vec2::new(0.0, 5.0),
                Direction::Down => Vec2::new(0.0, -5.0),
            };
        }
        player.position += player.speed * Tick::DT;
        player.speed *= 0.95;
    }
}

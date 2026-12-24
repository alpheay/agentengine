//! The state of the game, what changes it, and one step of it.
use agentengine::Tick;
use agentengine::core::Vec3;
use agentengine::reflect::Reflect;

#[derive(Reflect, Default)]
#[reflect(default)]
pub struct State {
    pub player: Player,
}

/// Slides over the ground and falls back to it after a jump.
#[derive(Reflect, Default)]
#[reflect(default)]
pub struct Player {
    /// Metres to the right, up, and to the back.
    pub position: Vec3,
    pub speed: Vec3,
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
    Ahead,
    Back,
    Up,
}

impl State {
    /// Compute one tick, a sixtieth of a second.
    pub fn step(&mut self, commands: &[Command]) {
        let player = &mut self.player;
        for Command::Push(direction) in commands {
            player.speed += match direction {
                Direction::Left => Vec3::new(-5.0, 0.0, 0.0),
                Direction::Right => Vec3::new(5.0, 0.0, 0.0),
                Direction::Ahead => Vec3::new(0.0, 0.0, -5.0),
                Direction::Back => Vec3::new(0.0, 0.0, 5.0),
                Direction::Up => Vec3::new(0.0, 5.0, 0.0),
            };
        }
        player.speed.y -= (9.81 * Tick::DT) as f32;
        player.position += player.speed * Tick::DT;
        if player.position.y <= 0.0 {
            player.position.y = 0.0;
            player.speed.y = 0.0;
            player.speed *= 0.95;
        }
    }
}

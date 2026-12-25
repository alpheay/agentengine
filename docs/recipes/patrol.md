# How does an enemy walk its rounds, and chase whoever it sees?

<!-- world: space -->
<!-- words: patrol, patrolling, guard, waypoint, waypoints, chase, follow player, enemy AI, sight, vision, vision cone, line of sight, see the player, stealth, detect, NavMeshAgent, NavigationAgent3D, AIController, perception, walk back and forth, chase me, chase the player -->

`walker` finds the way around everything solid, so the enemy only needs to know where to go: to the next place of its
round, or to whoever it sees. It sees what is near, in front of it, and not behind a wall.

```toml
[entities.guard]
at = [-9, 0, -8]
character = {}
animator = { model = "mannequin", graph = "person" }
material.color = "#c9543f"
turns = {}
walker = { speed = 2 }
sentry = { round = [[-9, 0, -8], [9, 0, -12], [9, 0, 2]] }
```

```rust
// At the top of `src/state.rs`:
use agentengine_game::nav::Goal;
// At the end of `src/state.rs`:
/// Walks from place to place, and after the player as long as it sees him.
#[derive(Clone, Reflect, Component)]
pub struct Sentry {
    pub round: Vec<Vec3>,
    #[reflect(default)]
    pub next: usize,
    /// Ticks for which it still looks for somebody it has seen.
    #[reflect(default)]
    pub alert: u32,
}
// In `types`:
types.add::<Sentry>();
// In `step`, before the physics:
if let Some(player) = self.world.find("player") {
    let eyes = self.world.global(player).origin + Vec3::UP * 1.5;
    let physics = &self.physics;
    self.world.each::<(&mut Sentry, &mut Walker, &Transform)>(|_, (sentry, walker, place)| {
        let from = place.position + Vec3::UP * 1.5;
        let way = eyes - from;
        // Within 12 metres, 50 degrees to each side, and nothing solid between.
        let ahead = place.forward().dot(way.normalized()) > 0.64;
        let sees = way.length() < 12. && (ahead || way.length() < 2.) && physics.wall(from, eyes).is_none();
        sentry.alert = if sees { 180 } else { sentry.alert.saturating_sub(1) };
        walker.speed = if sentry.alert > 0 { 3.8 } else { 2. };
        if sentry.alert > 0 {
            walker.go(player);
        } else if walker.has_arrived() || !matches!(walker.goal, Some(Goal::Point(_))) {
            sentry.next = (sentry.next + 1) % sentry.round.len().max(1);
            walker.go(sentry.round[sentry.next]);
        }
    });
}
```

`shot --overlay nav` draws the path. Behind a wall it forgets the player after three seconds and goes on with its round.
With hearing, fights, friends that it calls and three levels: `agentengine recipes enemy`.

```sh
agentengine run "until world/guard/sentry/next == 2 --max 1800; expect world/guard/sentry/alert == 0; set world/player/transform/position [9, 0, -4]; until world/guard/sentry/alert > 0 --max 900; step 60; shot; set world/player/transform/position [9, 0, 60]; until world/guard/sentry/alert == 0 --max 900; step 5; expect world/guard/walker/speed == 2"
```

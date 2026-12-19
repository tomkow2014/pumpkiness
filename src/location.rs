use pumpkin_plugin_api::{
    Player, Server, World,
    common::{BlockPos, Position},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
pub struct Location {
    world: String,
    dimension: String,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
}

impl Location {
    pub fn of(player: &Player) -> Self {
        let (x, y, z) = player.get_position();
        let world = player.get_world();
        Self {
            world: world.get_id(),
            dimension: world.get_dimension(),
            x,
            y,
            z,
            yaw: player.get_yaw(),
            pitch: player.get_pitch(),
        }
    }

    fn world(&self, server: &Server) -> Result<World, String> {
        server
            .get_all_worlds()
            .into_iter()
            .find(|world| self.matches(world))
            .ok_or_else(|| {
                format!(
                    "World '{}' ({}) is unavailable.",
                    self.world, self.dimension
                )
            })
    }

    pub fn home(server: &Server, player: &Player) -> Result<Self, String> {
        if player.get_health() <= 0.0 {
            return Err("Respawn before setting a home.".into());
        }
        let location = Self::of(player);
        location
            .safe_position(&location.world(server)?)
            .map_err(|reason| format!("Home not saved. {reason}"))?;
        Ok(location)
    }

    pub fn top(player: &Player) -> Result<Self, String> {
        let mut location = Self::of(player);
        let world = player.get_world();
        let x = location.x.floor() as i32;
        let z = location.z.floor() as i32;
        let y = world.get_top_block_y(x, z);
        // Some height maps report the first air block above the surface.
        let surface = f64::from(y)
            + if world.get_block_state(BlockPos { x, y, z }).is_air {
                0.0
            } else {
                1.0
            };
        if location.y >= surface - 0.01 {
            return Err("You are already at the top.".into());
        }
        location.y = surface;
        location.safe_position(&world)?;
        Ok(location)
    }

    /// Preview the landing block without loading chunks for a pending teleport.
    pub fn arrival_point(mut self, server: &Server) -> Option<Self> {
        let world = self.world(server).ok()?;
        (self.x, self.y, self.z) = self.safe_position(&world).ok()?;
        Some(self)
    }

    pub fn position(&self) -> Position {
        (self.x, self.y, self.z)
    }

    pub fn within(&self, other: &Self, radius: f64) -> bool {
        self.world == other.world
            && self.dimension == other.dimension
            && (self.x - other.x)
                .hypot(self.y - other.y)
                .hypot(self.z - other.z)
                <= radius
    }

    pub async fn teleport(&self, server: &Server, player: &Player) -> Result<(), String> {
        let world = self.world(server)?;
        let (x, _, z) = self.checked_position(&world)?;
        let (cx, cz) = (
            (x.floor() as i32).div_euclid(16),
            (z.floor() as i32).div_euclid(16),
        );
        if !world.is_chunk_loaded(cx, cz) && world.load_chunk(cx, cz, false).await.is_none() {
            return Err("The destination chunk is unavailable.".into());
        }
        let position = self.safe_position(&world)?;
        self.move_player(server, player, world, position).await
    }

    // Staff can follow a flying player without snapping to the block below.
    pub async fn teleport_exact(&self, server: &Server, player: &Player) -> Result<(), String> {
        let world = self.world(server)?;
        self.checked_position(&world)?;
        self.move_player(server, player, world, self.position())
            .await
    }

    async fn move_player(
        &self,
        server: &Server,
        player: &Player,
        world: World,
        position: Position,
    ) -> Result<(), String> {
        if player.get_health() <= 0.0 || server.get_player_by_uuid(player.get_id()).is_none() {
            return Err("The traveler is no longer available.".into());
        }
        if self.matches(&player.get_world()) {
            player
                .teleport(position, Some(self.yaw), Some(self.pitch), world)
                .await;
        } else {
            player
                .teleport_world(world, position, Some(self.yaw), Some(self.pitch))
                .await;
        }
        let actual = player.get_position();
        if !self.matches(&player.get_world())
            || (actual.0 - position.0).abs() > 0.01
            || (actual.1 - position.1).abs() > 0.01
            || (actual.2 - position.2).abs() > 0.01
        {
            return Err("Pumpkin did not move you to the requested destination.".into());
        }
        Ok(())
    }

    fn matches(&self, world: &World) -> bool {
        world.get_id() == self.world && world.get_dimension() == self.dimension
    }

    pub fn still_at(&self, player: &Player) -> bool {
        let (x, y, z) = player.get_position();
        self.matches(&player.get_world())
            && (self.x - x).abs() <= 0.05
            && (self.y - y).abs() <= 0.05
            && (self.z - z).abs() <= 0.05
    }

    fn checked_position(&self, world: &World) -> Result<Position, String> {
        if ![self.x, self.y, self.z].into_iter().all(f64::is_finite)
            || !self.yaw.is_finite()
            || !self.pitch.is_finite()
            || self.x.abs() >= 30_000_000.0
            || self.z.abs() >= 30_000_000.0
            || self.y < f64::from(world.get_min_y()) + 1.0
            || self.y > 1024.0
        {
            return Err("The destination is outside the supported world bounds.".into());
        }
        let x = self.x.floor() as i32;
        let y = self.y.floor() as i32;
        let z = self.z.floor() as i32;
        // Center the player so the standing hitbox stays inside the checked column.
        let position = (f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5);
        let border = world.get_world_border();
        if !border.contains(position.0 - 0.3, position.2 - 0.3)
            || !border.contains(position.0 + 0.3, position.2 + 0.3)
        {
            return Err("The destination is outside the world border.".into());
        }
        Ok(position)
    }

    fn safe_position(&self, world: &World) -> Result<Position, String> {
        let position = self.checked_position(world)?;
        let (x, y, z) = (
            position.0.floor() as i32,
            position.1 as i32,
            position.2.floor() as i32,
        );
        if world
            .get_chunk(x.div_euclid(16), z.div_euclid(16))
            .is_none()
        {
            return Err("The destination chunk is not loaded.".into());
        }
        let block = |y| world.get_block_state(BlockPos { x, y, z });
        let floor = block(y - 1);
        let floor_name = floor.block_name.trim_start_matches("minecraft:");
        if !floor.is_solid
            || !floor.is_full_cube
            || matches!(floor_name, "magma_block" | "cactus" | "powder_snow")
            || !block(y).is_air
            || !block(y + 1).is_air
        {
            return Err(
                "The destination needs a safe full block and two clear blocks above it.".into(),
            );
        }
        Ok(position)
    }
}

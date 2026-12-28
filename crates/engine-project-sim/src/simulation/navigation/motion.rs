//! Path following and character controller steering.
use super::*;

impl Follower {
    fn limited(&self) -> bool {
        let c = &self.config;
        c.acceleration.is_some()
            || c.deceleration.is_some()
            || c.turn_rate.is_some()
            || c.stopping_distance.is_some()
    }
    pub(super) fn on_link(&self) -> bool {
        let next = self.agent.next_index();
        self.links
            .iter()
            .any(|l| next > l.entry_index && next <= l.exit_index)
    }
    /// Path length still to walk before the agent stops; `flat` measures on XZ only.
    pub(super) fn remaining(&self, from: Vec3, flat: bool) -> f32 {
        let mut previous = from;
        let mut length = 0.;
        for &p in &self.agent.path()[self.agent.next_index()..] {
            let mut delta = p - previous;
            if flat {
                delta.y = 0.;
            }
            length += delta.length();
            previous = p;
        }
        (length - self.config.stopping_distance.unwrap_or(0.)).max(0.)
    }
    /// The speed after `dt` under the acceleration and braking limits.
    pub(super) fn profile(&self, remaining: f32, dt: f32) -> f32 {
        let mut target = self.config.speed;
        if let Some(d) = self.config.deceleration {
            target = target.min((2. * d * remaining).sqrt());
        }
        let v = self.motion.speed;
        let mut next = match self.config.acceleration {
            Some(a) => target.min(v + a * dt),
            None => target,
        };
        if let Some(d) = self.config.deceleration {
            next = next.max(v - d * dt).min(self.config.speed);
        }
        next.max(0.)
    }
    /// Turns towards `wanted` (XZ) at the turn rate; false while still turning.
    fn turn(&mut self, wanted: Vec3, dt: f32) -> bool {
        let Some(wanted) = Vec3::new(wanted.x, 0., wanted.z).try_normalize() else {
            return true;
        };
        let (Some(rate), Some(heading)) = (self.config.turn_rate, self.motion.heading) else {
            self.motion.heading = Some(wanted);
            return true;
        };
        let angle = heading.angle_between(wanted);
        let step = rate.to_radians() * dt;
        if angle <= step + 1e-4 {
            self.motion.heading = Some(wanted);
            return true;
        }
        let sign = if heading.cross(wanted).y < 0. {
            -1.
        } else {
            1.
        };
        self.motion.heading = Some(Quat::from_rotation_y(sign * step) * heading);
        false
    }
    /// Walks one tick within the kinematic limits.
    pub(super) fn walk(&mut self, dt: f32) -> Result<()> {
        if !self.limited() {
            self.agent.advance(dt, self.config.speed).map_err(mapped)?;
            return Ok(());
        }
        let position = self.agent.position();
        while self
            .agent
            .target()
            .is_some_and(|t| t.distance(position) < 1e-5)
        {
            self.agent.skip_waypoint();
        }
        let remaining = self.remaining(position, false);
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(());
        };
        if remaining <= 1e-3 {
            return self.stop();
        }
        if !self.turn(target - position, dt) {
            self.motion.speed = 0.;
            return Ok(());
        }
        self.motion.speed = self.profile(remaining, dt);
        let mut step = (self.motion.speed * dt).min(remaining);
        if self.config.turn_rate.is_some() {
            step = step.min(target.distance(position));
        }
        // One second at `step` units per second moves exactly `step` along the path.
        self.agent.advance(1., step).map_err(mapped)?;
        if self.remaining(self.agent.position(), false) <= 1e-3 {
            self.stop()?;
        }
        Ok(())
    }
    /// Ends the path where the agent stands.
    fn stop(&mut self) -> Result<()> {
        while !self.agent.arrived() {
            self.agent.skip_waypoint();
        }
        self.motion.speed = 0.;
        Ok(())
    }
    /// Steers a character controller along the path: returns its `desired_velocity`.
    pub(super) fn steer(&mut self, position: Vec3, dt: f32) -> Result<Vec3> {
        self.agent.set_position(position).map_err(mapped)?;
        let passing = CONTROLLER_TOLERANCE.max(self.motion.speed * dt);
        while let Some(t) = self.agent.target() {
            // Intermediate waypoints may be rounded off; the goal is approached closely.
            let last = self.agent.next_index() + 1 == self.agent.path().len();
            let reach = if last { CONTROLLER_TOLERANCE } else { passing };
            if (t.x - position.x).hypot(t.z - position.z) > reach {
                break;
            }
            self.agent.skip_waypoint();
        }
        let remaining = self.remaining(position, true);
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        };
        if remaining <= CONTROLLER_TOLERANCE {
            self.stop()?;
            return Ok(Vec3::ZERO);
        }
        let delta = Vec3::new(target.x - position.x, 0., target.z - position.z);
        if !self.turn(delta, dt) {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        }
        self.motion.speed = self.profile(remaining, dt);
        let speed = self.motion.speed.min(delta.length() / dt.max(1e-4));
        Ok(delta.normalize_or_zero() * speed)
    }
}

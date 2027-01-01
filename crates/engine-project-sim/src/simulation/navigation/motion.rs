//! Path following and character controller steering.
use super::*;

impl Follower {
    /// Cut the route once so every driver stops at the same point. The last
    /// point can be inside a segment, before an unvisited link endpoint.
    pub(super) fn set_path(&mut self, mut points: Vec<Vec3>, flat: bool) -> Result<()> {
        let mut stop = self.config.stopping_distance.unwrap_or(0.);
        let start = self.agent.position();
        self.route_points = points.len();
        while stop > 0. && !points.is_empty() {
            let i = points.len() - 1;
            let previous = if i > 0 { points[i - 1] } else { start };
            let last = points[i];
            // Discarded endpoints must still meet Agent::set_path's input bounds.
            if !last.is_finite() || last.abs().max_element() > 1e8 {
                return Err(invalid("Invalid navigation path"));
            }
            let length = distance(previous, last, flat);
            self.route_points = i;
            if stop < length {
                points[i] = last.lerp(previous, stop / length);
                break;
            }
            points.pop();
            stop -= length;
            if points.is_empty() {
                // An immediate arrival is distinct from a failed (empty) route.
                points.push(start);
                break;
            }
        }
        self.agent.set_path(points).map_err(mapped)
    }

    /// Install the remaining route in mesh coordinates. A stop inside a link still
    /// needs 3D travel to its clipped endpoint, but only `route_points` count for events.
    pub(super) fn set_crowd_path(&self, crowd: &mut Crowd, id: AgentId) -> Result<()> {
        let base = self.agent.next_index();
        let path = self.agent.path();
        let points = path[base..]
            .iter()
            .map(|p| Vec3::from(reframe(p.to_array(), self.frame, [0.0; 3])))
            .collect();
        let links = self
            .links
            .iter()
            .filter(|link| link.entry_index >= base && link.exit_index < path.len())
            .map(|link| RouteLink {
                entry_index: link.entry_index - base,
                exit_index: link.exit_index - base,
                ..*link
            })
            .collect();
        crowd.set_path_with_links(id, points, links).map_err(mapped)
    }

    /// A rejected or deferred replacement cannot leave any driver on the old route.
    pub(super) fn halt(&mut self, world: &mut World, entity: Entity) -> Result<()> {
        self.agent.set_path(Vec::new()).map_err(mapped)?;
        self.links.clear();
        self.motion.speed = 0.;
        self.notified = true;
        if std::mem::take(&mut self.motion.driving) {
            set_velocity(world, entity, Vec3::ZERO);
        }
        Ok(())
    }

    fn limited(&self) -> bool {
        let c = &self.config;
        c.acceleration.is_some()
            || c.deceleration.is_some()
            || c.turn_rate.is_some()
            || c.stopping_distance.is_some()
    }
    pub(super) fn on_link(&self) -> bool {
        let next = self.agent.next_index().min(self.route_points);
        self.links
            .iter()
            .any(|l| next > l.entry_index && next <= l.exit_index)
    }
    /// Ground steering is planar. Crowd link traversal and direct walking use 3D distance.
    pub(super) fn remaining(&self, from: Vec3, flat: bool) -> f32 {
        let mut previous = from;
        let mut length = 0.;
        let next = self.agent.next_index();
        let first = self.links.partition_point(|link| link.exit_index < next);
        let mut links = self.links[first..].iter().peekable();
        for (index, &p) in self.agent.path().iter().enumerate().skip(next) {
            let crossing =
                self.crowd.is_some() && links.next_if(|l| l.exit_index == index).is_some();
            length += distance(previous, p, flat && !crossing);
            previous = p;
        }
        length
    }
    /// The speed after `dt` under the acceleration and braking limits.
    pub(super) fn profile(&self, remaining: f32, dt: f32, tolerance: f32) -> f32 {
        let mut target = self.config.speed;
        if let Some(d) = self.config.deceleration.filter(|_| dt > 0.) {
            // For n moving ticks the shortest legal stop from v takes
            // dt * (n * v - d * dt * n * (n - 1) / 2). Invert this sum so
            // even the step into the final position can brake to zero.
            let h = f64::from(dt);
            let drop = f64::from(d) * h;
            // A driver can return zero as soon as it reaches its arrival radius.
            let travel = f64::from((remaining - tolerance).max(0.)) / h;
            let n = (((1. + 8. * travel / drop).sqrt() - 1.) * 0.5)
                .ceil()
                .max(1.);
            let limit = if n == 1. {
                // Enter the radius at a speed that can stop on the next update.
                // Aim inside it to avoid approaching the boundary asymptotically.
                drop.min(f64::from(remaining) / h)
            } else {
                travel / n + drop * (n - 1.) * 0.5
            };
            target = target.min(limit as f32);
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
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(());
        };
        if !self.turn(target - position, dt) {
            self.motion.speed = 0.;
            return Ok(());
        }
        let remaining = if self.config.turn_rate.is_some() {
            target.distance(position)
        } else {
            self.remaining(position, false)
        };
        self.motion.speed = self.profile(remaining, dt, 0.);
        let step = (self.motion.speed * dt).min(remaining);
        // One second at `step` units per second moves exactly `step` along the path.
        self.agent.advance(1., step).map_err(mapped)?;
        Ok(())
    }
    /// Steers a character controller along the path: returns its `desired_velocity`.
    pub(super) fn steer(&mut self, position: Vec3, dt: f32) -> Result<Vec3> {
        self.agent.set_position(position).map_err(mapped)?;
        let brake_turns = self.config.turn_rate.is_some() && self.config.deceleration.is_some();
        let passing = CONTROLLER_TOLERANCE.max(self.motion.speed * dt);
        while let Some(t) = self.agent.target() {
            // Intermediate waypoints may be rounded off; the goal is approached closely.
            let last = self.agent.next_index() + 1 == self.agent.path().len();
            let reach = if last || brake_turns {
                CONTROLLER_TOLERANCE
            } else {
                passing
            };
            if (t.x - position.x).hypot(t.z - position.z) > reach {
                break;
            }
            self.agent.skip_waypoint();
        }
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        };
        let delta = Vec3::new(target.x - position.x, 0., target.z - position.z);
        if !self.turn(delta, dt) {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        }
        let remaining = if brake_turns {
            delta.length()
        } else {
            self.remaining(position, true)
        };
        self.motion.speed = self.profile(remaining, dt, CONTROLLER_TOLERANCE);
        let speed = self.motion.speed.min(delta.length() / dt.max(1e-4));
        Ok(delta.normalize_or_zero() * speed)
    }
}

fn distance(a: Vec3, b: Vec3, flat: bool) -> f32 {
    let delta = b - a;
    if flat {
        delta.x.hypot(delta.z)
    } else {
        delta.length()
    }
}

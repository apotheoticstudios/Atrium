//! A smooth cloth around a part of a mesh: it goes over gaps and over everything that is small, so nothing of
//! that is left in it. It is made anew and takes no point of the mesh. The outfit builder uses this file too.
use std::collections::HashMap;

pub type Point = [f32; 3];

const AXES: [usize; 3] = [0, 1, 2];

/// How far each place of a box is from a surface, and below zero inside of it.
pub struct Field {
    low: Point,
    cell: f32,
    size: [usize; 3],
    far: Vec<f32>,
}

/// A surface with its way out at each point.
#[derive(Default)]
pub struct Sheet {
    pub points: Vec<Point>,
    pub normals: Vec<Point>,
    pub triangles: Vec<[u16; 3]>,
}

/// An edge that a height goes through, by its two points.
type Edge = [u16; 2];
/// A line in one height.
type Line = [[f32; 2]; 2];

/// What a height goes through, each thing that hangs together by itself. Where the mesh is open, such as at an arm
/// that was left out, the nearest ends are joined.
pub fn loops(points: &[Point], triangles: &[[u16; 3]], height: f32) -> Vec<Vec<Line>> {
    let up = |at: u16| points[usize::from(at)][2];
    let place = |[a, b]: Edge| {
        let share = (height - up(a)) / (up(b) - up(a));
        let [a, b] = [a, b].map(|at| points[usize::from(at)]);
        [0, 1].map(|i| a[i] + (b[i] - a[i]) * share)
    };
    let mut next: HashMap<Edge, Vec<Edge>> = HashMap::new();
    for corners in triangles {
        let mut through = [[0, 1], [1, 2], [2, 0]]
            .into_iter()
            .map(|side| side.map(|end| corners[end]))
            .filter(|[a, b]| (up(*a) < height) != (up(*b) < height))
            .map(|[a, b]| [a.min(b), a.max(b)]);
        if let (Some(a), Some(b)) = (through.next(), through.next())
            && a != b
        {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
    }
    let mut ends: Vec<Edge> = next
        .iter()
        .filter(|(_, others)| others.len() % 2 == 1)
        .map(|(edge, _)| *edge)
        .collect();
    ends.sort_unstable();
    let far = |a: Edge, b: Edge| {
        let [a, b] = [a, b].map(place);
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
    };
    while let Some(nearest) = (0..ends.len())
        .flat_map(|a| (0..a).map(move |b| (b, a)))
        .min_by(|one, two| {
            let [one, two] = [one, two].map(|(a, b)| far(ends[*a], ends[*b]));
            one.total_cmp(&two)
        })
    {
        let (b, a) = (ends.remove(nearest.1), ends.remove(nearest.0));
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut starts: Vec<Edge> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut all = Vec::new();
    for start in starts {
        let (mut lines, mut todo) = (Vec::new(), vec![start]);
        while let Some(now) = todo.pop() {
            for other in next.remove(&now).unwrap_or_default() {
                // Each line is there from both of its ends, and the other one is gone once it was there.
                if next.contains_key(&other) {
                    lines.push([now, other].map(place));
                }
                todo.push(other);
            }
        }
        if !lines.is_empty() {
            all.push(lines);
        }
    }
    all
}

/// From the smallest to the largest number of a loop, from left to right or from back to front.
pub fn ends(lines: &[Line], i: usize) -> [f32; 2] {
    let numbers = || lines.iter().flatten().map(|at| at[i]);
    [
        numbers().fold(f32::MAX, f32::min),
        numbers().fold(f32::MIN, f32::max),
    ]
}

impl Field {
    /// Everything that is inside of any outline counts as full, so what a mesh has inside of itself is not there.
    /// `None` if the box is far too large, as with a damaged file.
    pub fn of(
        points: &[Point],
        triangles: &[[u16; 3]],
        [low, high]: [Point; 2],
        cell: f32,
    ) -> Option<Self> {
        let mut field = Self::full(points, triangles, [low, high], cell)?;
        let mut near = vec![(f32::MAX, [0.; 3]); field.far.len()];
        for corners in triangles {
            let corners = corners.map(|at| points[usize::from(at)]);
            let range = AXES.map(|i| {
                let numbers = corners.map(|corner| (corner[i] - low[i]) / cell);
                let from = numbers.into_iter().fold(f32::MAX, f32::min) - 1.5;
                let to = numbers.into_iter().fold(f32::MIN, f32::max) + 1.5;
                (from.max(0.).ceil() as usize)..((to + 1.).max(0.) as usize).min(field.size[i])
            });
            for z in range[2].clone() {
                for y in range[1].clone() {
                    for x in range[0].clone() {
                        let at = field.index([x, y, z]);
                        let place = field.place([x, y, z]);
                        let one = nearest(place, corners);
                        let way = minus(place, one);
                        if dot(way, way) < near[at].0 {
                            near[at] = (dot(way, way), one);
                        }
                    }
                }
            }
        }
        // Only the outer surface counts, so the exact distance is for the places beside it.
        let far = (1.5 * cell).powi(2);
        field.spread(|at| (near[at].0 < far).then_some(near[at].1));
        Some(field)
    }

    /// Only whether each place is inside, as one cell more or less.
    pub fn full(
        points: &[Point],
        triangles: &[[u16; 3]],
        [low, high]: [Point; 2],
        cell: f32,
    ) -> Option<Self> {
        const MOST: f32 = 3e6;
        let wide = AXES.map(|i| ((high[i] - low[i]) / cell).ceil() + 1.);
        let count: f32 = wide.iter().product();
        if !(wide.iter().all(|n| *n >= 3.) && count < MOST) {
            return None;
        }
        let size = wide.map(|n| n as usize);
        let mut field = Self {
            low,
            cell,
            size,
            far: vec![cell; size.iter().product()],
        };
        for z in 0..size[2] {
            // A bit beside the round numbers that points often have.
            let height = low[2] + (z as f32 + 0.0137) * cell;
            for lines in loops(points, triangles, height) {
                for y in 0..size[1] {
                    let at = low[1] + (y as f32 + 0.0071) * cell;
                    let through = lines.iter().filter(|[a, b]| (a[1] < at) != (b[1] < at));
                    let mut through: Vec<f32> = through
                        .map(|[a, b]| a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]))
                        .collect();
                    through.sort_by(f32::total_cmp);
                    for pair in through.as_chunks::<2>().0 {
                        let [from, to] = pair.map(|x| (x - low[0]) / cell);
                        let from = from.max(0.).ceil() as usize;
                        let to = ((to + 1.).max(0.) as usize).min(size[0]);
                        for x in from..to {
                            field.far[(z * size[1] + y) * size[0] + x] = -cell;
                        }
                    }
                }
            }
        }
        Some(field)
    }

    fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        (z * self.size[1] + y) * self.size[0] + x
    }

    fn place(&self, at: [usize; 3]) -> Point {
        AXES.map(|i| self.low[i] + at[i] as f32 * self.cell)
    }

    fn spot(&self, at: usize) -> [usize; 3] {
        let [wide, long, _] = self.size;
        [at % wide, at / wide % long, at / wide / long]
    }

    fn steps(&self) -> [usize; 3] {
        [1, self.size[0], self.size[0] * self.size[1]]
    }

    /// Whether this place is inside. What is not in the box is outside.
    pub fn is_in(&self, place: Point) -> bool {
        let at = AXES.map(|i| ((place[i] - self.low[i]) / self.cell).round());
        let is_there = AXES
            .iter()
            .all(|i| at[*i] >= 0. && at[*i] < self.size[*i] as f32);
        is_there && self.far[self.index(at.map(|n| n as usize))] < 0.
    }

    /// How far this place is from the surface, and the way out. `None` outside of the box.
    pub fn at(&self, place: Point) -> Option<(f32, Point)> {
        let at = AXES.map(|i| (place[i] - self.low[i]) / self.cell);
        let is_there = AXES
            .iter()
            .all(|i| at[*i] >= 0. && at[*i] < self.size[*i] as f32 - 1.);
        if !is_there {
            return None;
        }
        let first = self.index(at.map(|n| n as usize));
        let share = at.map(f32::fract);
        let steps = self.steps();
        let (mut far, mut way) = (0., [0.; 3]);
        for corner in 0..8 {
            let bits = AXES.map(|i| corner >> i & 1);
            let own = self.far[first + AXES.iter().map(|i| bits[*i] * steps[*i]).sum::<usize>()];
            let parts = AXES.map(|i| [1. - share[i], share[i]][bits[i]]);
            far += own * parts[0] * parts[1] * parts[2];
            for i in AXES {
                let sign = [-1., 1.][bits[i]];
                way[i] += own * sign * parts[(i + 1) % 3] * parts[(i + 2) % 3];
            }
        }
        Some((far, straight(way)))
    }

    /// Takes the distance anew from where the sign changes. `exact` can know the nearest place of the surface better,
    /// for a place beside it.
    fn spread(&mut self, exact: impl Fn(usize) -> Option<Point>) {
        let steps = self.steps();
        let mut nearest: Vec<Option<Point>> = vec![None; self.far.len()];
        for (at, own) in self.far.iter().enumerate() {
            let spot = self.spot(at);
            let (mut sum, mut way) = (0., [0.; 3]);
            for i in AXES {
                let before = (spot[i] > 0).then(|| self.far[at - steps[i]]);
                let after = (spot[i] + 1 < self.size[i]).then(|| self.far[at + steps[i]]);
                way[i] = after.unwrap_or(*own) - before.unwrap_or(*own);
                let others = before.into_iter().chain(after);
                let others = others.filter(|other| (*other < 0.) != (*own < 0.));
                let share = others.map(|other| own.abs() / (own.abs() + other.abs()).max(1e-9));
                if let Some(share) = share.min_by(f32::total_cmp) {
                    sum += (share * self.cell).max(1e-4 * self.cell).powi(-2);
                }
            }
            if sum > 0. {
                nearest[at] = exact(at).or_else(|| {
                    let (place, way) = (self.place(spot), straight(way));
                    let far = sum.powf(-0.5) * own.signum();
                    Some(AXES.map(|i| place[i] - way[i] * far))
                });
            }
        }
        let far = |place: Point, other: Point| {
            let way = minus(place, other);
            dot(way, way)
        };
        // From each corner of the box to the other one, each place asks those beside it for their nearest one.
        for turn in 0..8 {
            let turned = |i: usize, n: usize| {
                if turn >> i & 1 == 0 {
                    n
                } else {
                    self.size[i] - 1 - n
                }
            };
            for z in (0..self.size[2]).map(|n| turned(2, n)) {
                for y in (0..self.size[1]).map(|n| turned(1, n)) {
                    for x in (0..self.size[0]).map(|n| turned(0, n)) {
                        let spot = [x, y, z];
                        let (at, place) = (self.index(spot), self.place(spot));
                        let mut best = nearest[at].map(|one| (far(place, one), one));
                        for i in AXES {
                            // Only from where this turn has been already.
                            let is_first = spot[i] == turned(i, 0);
                            let before = (!is_first).then(|| {
                                let is_up = turn >> i & 1 == 0;
                                nearest[if is_up { at - steps[i] } else { at + steps[i] }]
                            });
                            if let Some(one) = before.flatten()
                                && best.is_none_or(|(known, _)| far(place, one) < known)
                            {
                                best = Some((far(place, one), one));
                            }
                        }
                        nearest[at] = best.map(|(_, one)| one);
                    }
                }
            }
        }
        for (at, nearest) in nearest.into_iter().enumerate() {
            let place = self.place(self.spot(at));
            let own = nearest.map_or(f32::MAX, |one| far(place, one).sqrt());
            self.far[at] = if self.far[at] < 0. { -own } else { own };
        }
    }

    fn shift(&mut self, by: f32) {
        self.far.iter_mut().for_each(|far| *far += by);
    }

    /// Each place as the middle of those around it, the more the nearer they are.
    fn soft(&self, wide: f32) -> Vec<f32> {
        let wide = wide / self.cell;
        let reach = (wide * 2.5).ceil() as usize;
        let share = |n: usize| (-(n as f32 / wide).powi(2) / 2.).exp();
        let all: f32 = (1..=reach).map(|n| 2. * share(n)).sum::<f32>() + 1.;
        let shares: Vec<f32> = (0..=reach).map(|n| share(n) / all).collect();
        let mut far = self.far.clone();
        for (i, step) in self.steps().into_iter().enumerate() {
            let old = far.clone();
            for (at, far) in far.iter_mut().enumerate() {
                // Behind the edge it goes on as it is there.
                let here = at / step % self.size[i];
                let (before, after) = (here, self.size[i] - 1 - here);
                let both =
                    |n: usize| old[at - n.min(before) * step] + old[at + n.min(after) * step];
                let others = (1..=reach).map(|n| both(n) * shares[n]);
                *far = old[at] * shares[0] + others.sum::<f32>();
            }
        }
        far
    }

    /// Without the steps that its places make.
    pub fn softly(mut self) -> Self {
        self.spread(|_| None);
        self.far = self.soft(self.cell);
        self
    }

    /// Goes over each gap that is narrower than twice `gap`, and takes off everything that is thinner than twice
    /// `small`. Then it goes straight over what is hollow where `is_tight` says so for a height. Nothing that is not
    /// much longer than `wide` is left, and the rest stays as it is, or the cloth would not have the shape of the body.
    pub fn into_cloth(
        mut self,
        [gap, small, wide]: [f32; 3],
        is_tight: impl Fn(f32) -> bool,
    ) -> Self {
        self.move_out(-gap);
        self.move_out(small);
        // A low hill is left where something small was. It has to go before this makes a long one of two of them.
        self.smooth(wide);
        self.tighten(is_tight);
        self.move_out(-gap);
        self.smooth(wide);
        self
    }

    /// Takes off the short waves.
    fn smooth(&mut self, wide: f32) {
        self.spread(|_| None);
        // Each turn puts back half of what the one before took from a long wave, and nearly nothing of a short one.
        let own = self.far.clone();
        let mut all = vec![0.; own.len()];
        for _ in 0..4 {
            self.far = own.iter().zip(&all).map(|(own, all)| own - all).collect();
            let more = self.soft(wide);
            all.iter_mut()
                .zip(more)
                .for_each(|(all, more)| *all += more);
        }
        self.far = all;
    }

    /// Moves the surface in by this much and out again, or the other way if it is below zero.
    fn move_out(&mut self, by: f32) {
        self.shift(by);
        self.spread(|_| None);
        self.shift(-by);
    }

    /// At these heights, what is between two places of the body belongs to it, as below a band that goes around it.
    fn tighten(&mut self, is_tight: impl Fn(f32) -> bool) {
        let [wide, long, high] = self.size;
        for z in 0..high {
            if !is_tight(self.low[2] + z as f32 * self.cell) {
                continue;
            }
            let first = z * wide * long;
            let mut edge = Vec::new();
            for at in first..first + wide * long {
                let [x, y, _] = self.spot(at);
                for (i, step, is_last) in [(0, 1, x + 1 == wide), (1, wide, y + 1 == long)] {
                    let own = self.far[at];
                    if !is_last && (own < 0.) != (self.far[at + step] < 0.) {
                        let mut place = [x as f32, y as f32];
                        place[i] += own / (own - self.far[at + step]);
                        edge.push(place);
                    }
                }
            }
            let edge = hull(edge);
            if edge.len() < 3 {
                continue;
            }
            for at in first..first + wide * long {
                let [x, y, _] = self.spot(at);
                let sides = (0..edge.len()).map(|n| {
                    let ([ax, ay], [bx, by]) = (edge[n], edge[(n + 1) % edge.len()]);
                    let (to_x, to_y) = (bx - ax, by - ay);
                    ((x as f32 - ax) * to_y - (y as f32 - ay) * to_x) / to_x.hypot(to_y)
                });
                let far = sides.fold(f32::MIN, f32::max) * self.cell;
                self.far[at] = self.far[at].min(far);
            }
        }
    }

    /// The surface at this distance from it, only where `beyond` is below zero, and then the lids that close it there.
    /// Both end exactly on that line, so the edge is as smooth as the line is.
    pub fn sheet(&self, out: f32, beyond: impl Fn(Point) -> f32) -> Option<[Sheet; 2]> {
        // A lid is that much wider, or a fine line could be between the two.
        const OVER: f32 = 0.04;
        let far = |place| self.at(place).map_or(f32::MAX, |(far, _)| far - out);
        let outer = self.shell(|at| self.far[at] - out)?;
        let lids = self.shell(|at| beyond(self.place(self.spot(at))))?;
        Some([
            self.within(outer, |place| -beyond(place))?,
            self.within(lids, |place| OVER - far(place))?,
        ])
    }

    /// Only the part of it where `inside` is more than zero, with the ways out that the surface itself has there. So
    /// no dark line is at the edge.
    fn within(&self, mut sheet: Sheet, inside: impl Fn(Point) -> f32) -> Option<Sheet> {
        let Sheet {
            points,
            normals,
            triangles,
        } = &mut sheet;
        let mut deep: Vec<f32> = points.iter().map(|point| inside(*point)).collect();
        split(triangles, &deep, |[one, two], share| {
            let at = u16::try_from(points.len()).ok()?;
            points.push(AXES.map(|i| points[one][i] + (points[two][i] - points[one][i]) * share));
            Some(at)
        })?;
        deep.resize(points.len(), 0.);
        triangles.retain(|corners| corners.iter().any(|at| deep[usize::from(*at)] > 0.));
        let ways = points.iter().map(|point| self.at(*point));
        normals.extend(ways.map(|found| found.map_or([0.; 3], |(_, way)| way)));
        Some(sheet)
    }

    /// Where this is zero, closed at the edge of the box. It has no ways out yet.
    fn shell(&self, far: impl Fn(usize) -> f32) -> Option<Sheet> {
        let far: Vec<f32> = (0..self.far.len())
            .map(|at| {
                let spot = self.spot(at);
                let mut all = AXES.iter();
                let is_edge = all.any(|i| spot[*i] == 0 || spot[*i] + 1 == self.size[*i]);
                if is_edge {
                    far(at).max(self.cell / 2.)
                } else {
                    far(at)
                }
            })
            .collect();
        let steps = self.steps();
        let mut sheet = Sheet::default();
        let mut known = vec![0u16; far.len()];
        for here in 0..far.len() {
            let spot = self.spot(here);
            if AXES.iter().any(|i| spot[*i] + 1 == self.size[*i]) {
                continue;
            }
            let corners: [f32; 8] = std::array::from_fn(|corner| {
                far[here
                    + AXES
                        .iter()
                        .map(|i| (corner >> i & 1) * steps[*i])
                        .sum::<usize>()]
            });
            let inside = corners.iter().filter(|far| **far < 0.).count();
            if inside == 0 || inside == 8 {
                continue;
            }
            let (mut sum, mut count) = ([0.; 3], 0.);
            for (from, own) in corners.iter().enumerate() {
                for i in AXES {
                    let to = from | 1 << i;
                    if to == from || (*own < 0.) == (corners[to] < 0.) {
                        continue;
                    }
                    count += 1.;
                    for k in AXES {
                        sum[k] += (from >> k & 1) as f32;
                    }
                    sum[i] += own / (own - corners[to]);
                }
            }
            known[here] = u16::try_from(sheet.points.len()).ok()?;
            let place = AXES.map(|i| self.low[i] + (spot[i] as f32 + sum[i] / count) * self.cell);
            sheet.points.push(place);
            // The four cells around each edge that the surface goes through.
            for i in AXES {
                let is_in = far[here] < 0.;
                if is_in == (far[here + steps[i]] < 0.) {
                    continue;
                }
                let [one, two] = [steps[(i + 1) % 3], steps[(i + 2) % 3]];
                let [p, q, r, s] =
                    [here - one - two, here - two, here, here - one].map(|at| known[at]);
                let both = if is_in {
                    [[p, q, r], [p, r, s]]
                } else {
                    [[p, r, q], [p, s, r]]
                };
                sheet.triangles.extend(both);
            }
        }
        Some(sheet)
    }
}

/// Splits the triangles where `deep` changes its sign, so that each of them is on one side. `between` makes the point
/// for two others, and gets how far it is from the first to the second. Both triangles at an edge get the same one.
pub fn split(
    triangles: &mut Vec<[u16; 3]>,
    deep: &[f32],
    mut between: impl FnMut([usize; 2], f32) -> Option<u16>,
) -> Option<()> {
    let mut known = HashMap::new();
    for i in 0..triangles.len() {
        let corners = triangles[i];
        let is_in = corners.map(|at| deep[usize::from(at)] > 0.);
        // The one that is alone on its side.
        let Some(alone) = (0..3).find(|n| (0..3).all(|m| m == *n || is_in[m] != is_in[*n])) else {
            continue;
        };
        let [a, b, c] = [0, 1, 2].map(|n| corners[(alone + n) % 3]);
        let mut new = |to: u16| {
            let edge = [a.min(to), a.max(to)];
            if let Some(at) = known.get(&edge) {
                return Some(*at);
            }
            let ends = edge.map(usize::from);
            let [one, two] = ends.map(|at| deep[at]);
            let at = between(ends, one / (one - two))?;
            known.insert(edge, at);
            Some(at)
        };
        let [to_b, to_c] = [new(b)?, new(c)?];
        triangles[i] = [a, to_b, to_c];
        triangles.extend([[to_b, b, c], [to_b, c, to_c]]);
    }
    Some(())
}

/// The corners around all of these, without those that are inside or on a side.
fn hull(mut all: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut edge: Vec<[f32; 2]> = Vec::new();
    for _ in 0..2 {
        let first = edge.len();
        for place in &all {
            while let [.., a, b] = edge[first..]
                && (b[0] - a[0]) * (place[1] - a[1]) <= (b[1] - a[1]) * (place[0] - a[0])
            {
                edge.pop();
            }
            edge.push(*place);
        }
        edge.pop();
        all.reverse();
    }
    edge
}

/// The same way with the length 1. Nothing if it has no way.
pub fn straight(way: Point) -> Point {
    let length = dot(way, way).sqrt();
    if length > 1e-9 {
        way.map(|n| n / length)
    } else {
        [0.; 3]
    }
}

pub fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn minus(a: Point, b: Point) -> Point {
    AXES.map(|i| a[i] - b[i])
}

/// The nearest place of a triangle.
fn nearest(place: Point, [a, b, c]: [Point; 3]) -> Point {
    let (ab, ac, ap) = (minus(b, a), minus(c, a), minus(place, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let to = |v: f32, w: f32| AXES.map(|i| a[i] + ab[i] * v + ac[i] * w);
    if d1 <= 0. && d2 <= 0. {
        return to(0., 0.);
    }
    let bp = minus(place, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return to(1., 0.);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return to(d1 / (d1 - d3), 0.);
    }
    let cp = minus(place, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return to(0., 1.);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return to(0., d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return to(1. - w, w);
    }
    let all = va + vb + vc;
    to(vb / all, vc / all)
}

/// Plain solids for tests, here and in `figure`.
#[cfg(test)]
pub mod solids {
    use super::*;

    /// A mesh of everything where `far` is below zero.
    pub fn mesh(far: impl Fn(Point) -> f32, [low, high]: [Point; 2], cell: f32) -> Sheet {
        let size = AXES.map(|i| ((high[i] - low[i]) / cell) as usize + 1);
        let mut field = Field {
            low,
            cell,
            size,
            far: vec![0.; size.iter().product()],
        };
        for at in 0..field.far.len() {
            field.far[at] = far(field.place(field.spot(at)));
        }
        let [sheet, lids] = field.sheet(0., |_| -1.).unwrap();
        assert!(lids.triangles.is_empty());
        sheet
    }

    /// From one place to another, with this much around them.
    pub fn stick(place: Point, [a, b]: [Point; 2], [from, to]: [f32; 2]) -> f32 {
        let (way, own) = (minus(b, a), minus(place, a));
        let share = (dot(way, own) / dot(way, way).max(1e-9)).clamp(0., 1.);
        let rest = AXES.map(|i| own[i] - way[i] * share);
        dot(rest, rest).sqrt() - (from + (to - from) * share)
    }

    pub fn ball(place: Point, middle: Point, wide: f32) -> f32 {
        stick(place, [middle, middle], [wide; 2])
    }
}

#[cfg(test)]
mod tests {
    use super::solids::*;
    use super::*;

    const BOX: [Point; 2] = [[-20.; 3], [20.; 3]];

    fn cloth(far: impl Fn(Point) -> f32) -> Sheet {
        let mesh = mesh(far, BOX, 0.7);
        let field = Field::of(&mesh.points, &mesh.triangles, BOX, 0.8).unwrap();
        let [sheet, _] = field
            .into_cloth([3.5, 3.5, 2.5], |_| true)
            .sheet(0., |_| -1.)
            .unwrap();
        sheet
    }

    /// How far the surface is from a ball around nothing, and by how many degrees it looks another way.
    fn beside(sheet: &Sheet, middle: Point, wide: f32) -> [f32; 2] {
        let all = sheet.points.iter().zip(&sheet.normals);
        all.fold([0.; 2], |[far, turned], (point, normal)| {
            let way = minus(*point, middle);
            let angle = dot(straight(way), *normal).min(1.).acos().to_degrees();
            [
                far.max((dot(way, way).sqrt() - wide).abs()),
                turned.max(angle),
            ]
        })
    }

    #[test]
    fn a_large_ball_stays_as_it_is_and_looks_out() {
        let middle = [0., 0., 0.3];
        let sheet = cloth(|place| ball(place, middle, 10.));
        assert!(sheet.points.len() > 1000);
        let [far, turned] = beside(&sheet, middle, 10.);
        assert!(far < 0.25 && turned < 5., "{far} {turned}");
        // Each triangle looks out too.
        for corners in &sheet.triangles {
            let [a, b, c] = corners.map(|at| sheet.points[usize::from(at)]);
            let (ab, ac) = (minus(b, a), minus(c, a));
            let way = AXES.map(|i| {
                let [j, k] = [(i + 1) % 3, (i + 2) % 3];
                ab[j] * ac[k] - ab[k] * ac[j]
            });
            assert!(dot(way, a) >= 0.);
        }
    }

    #[test]
    fn nothing_small_is_left_outside_or_inside() {
        let plain = |place| ball(place, [0.; 3], 10.);
        // A small one on it, a hole into it, and one that is only inside.
        let with = |place| {
            let more = plain(place).min(ball(place, [0., 10.5, 0.], 1.6));
            let hole = stick(place, [[0., -14., 0.], [0., -3., 0.]], [1.4; 2]);
            more.max(-hole)
        };
        assert!(with([0., 11.9, 0.]) < 0. && with([0., -9., 0.]) > 0.);
        // Only a low and soft hill is left of what was 2.1 high.
        let [far, turned] = beside(&cloth(with), [0.; 3], 10.);
        assert!(far < 0.5 && turned < 12., "{far} {turned}");
    }

    #[test]
    fn what_is_cut_off_is_closed_and_ends_there() {
        let mesh = mesh(|place| ball(place, [0.; 3], 10.), BOX, 0.7);
        let field = Field::of(&mesh.points, &mesh.triangles, BOX, 0.8).unwrap();
        let both = field.sheet(0.5, |[_, _, z]| z.abs() - 4.).unwrap();
        let wide = (10.5_f32 * 10.5 - 16.).sqrt();
        for sheet in both {
            let mut edges: HashMap<[u16; 2], usize> = HashMap::new();
            for corners in &sheet.triangles {
                let all = corners.map(|at| sheet.points[usize::from(at)]);
                assert!(all.iter().all(|point| point[2].abs() < 4.01));
                for [a, b] in [[0, 1], [1, 2], [2, 0]].map(|side| side.map(|end| corners[end])) {
                    *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
            // Where one of them ends, the other one does too: on a clean line, without steps as large as the cells.
            let free = edges.iter().filter(|(_, count)| **count == 1);
            let free: Vec<Point> = free
                .flat_map(|(ends, _)| ends.map(|at| sheet.points[usize::from(at)]))
                .collect();
            assert!(free.len() > 200);
            for [x, y, z] in free {
                let off = [(z.abs() - 4.).abs(), (x.hypot(y) - wide).abs()];
                assert!(off[0] < 0.01 && off[1] < 0.12, "{off:?}");
            }
        }
    }

    #[test]
    fn an_open_side_is_closed_straight() {
        // Half of a ball without its flat side: the outline is open from one end to the other.
        let mut mesh = mesh(|place| ball(place, [0.; 3], 10.), BOX, 0.7);
        let is_left = |at: u16| mesh.points[usize::from(at)][0] < 0.;
        mesh.triangles
            .retain(|corners| corners.iter().all(|at| is_left(*at)));
        let field = Field::full(&mesh.points, &mesh.triangles, BOX, 0.8).unwrap();
        assert!(field.is_in([-5., 0., 0.]) && field.is_in([-1.5, 0., 5.]));
        assert!(!field.is_in([2., 0., 0.]) && !field.is_in([-5., 15., 0.]));
        assert!(!field.is_in([99., 0., 0.]));
    }

    #[test]
    fn a_damaged_size_gives_nothing() {
        for high in [f32::NAN, f32::INFINITY, 1e6, -20.] {
            assert!(Field::full(&[], &[], [[-20.; 3], [20., 20., high]], 0.8).is_none());
        }
    }
}

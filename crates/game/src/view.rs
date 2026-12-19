//! Всё, что видно. Мир меняется рывками по тикам, а здесь он сглаживается.

use std::collections::HashMap;

use macroquad::prelude::*;
use macroquad::rand::gen_range;
use tlr_sim::settler::FEAR_MAX;
use tlr_sim::{Action, Hex, HexMap, Item, Settler, Terrain, Tile, World, noise, world};

pub const DARKNESS: Color = Color::new(0.012, 0.012, 0.022, 1.0);
pub const FLAME: Color = Color::new(1.0, 0.72, 0.30, 1.0);
const EMBER: Color = Color::new(0.95, 0.36, 0.10, 1.0);
/// Гексов в одном вызове отрисовки: у macroquad предел 5000 индексов.
const HEXES_PER_MESH: usize = 250;

pub struct Camera {
    pub center: Vec2,
    /// Радиус гекса в пикселях.
    pub zoom: f32,
}

impl Camera {
    pub fn to_screen(&self, p: impl Into<Vec2>) -> Vec2 {
        (p.into() - self.center) * self.zoom + screen_center()
    }

    pub fn to_plane(&self, p: Vec2) -> Vec2 {
        (p - screen_center()) / self.zoom + self.center
    }

    fn sees(&self, at: Vec2) -> bool {
        let m = self.zoom * 2.0;
        at.x > -m && at.y > -m && at.x < screen_width() + m && at.y < screen_height() + m
    }
}

fn screen_center() -> Vec2 {
    vec2(screen_width(), screen_height()) / 2.0
}

/// Сглаженный облик гекса.
#[derive(Clone, Copy, Default)]
struct Look {
    brightness: f32,
    /// 1 — живой цвет, 0 — серое воспоминание.
    warmth: f32,
}

impl Look {
    fn of(world: &World, hex: Hex, tile: &Tile) -> Self {
        match tile.dark_since {
            None => Self { brightness: 0.18 + world.light(hex), warmth: 1.0 },
            Some(since) => {
                let left = 1.0 - (world.now() - since) as f32 / world::MEMORY_TICKS as f32;
                Self { brightness: 0.22 * left.clamp(0.0, 1.0), warmth: 0.0 }
            }
        }
    }

    /// Цвет всегда непрозрачный: полупрозрачный кадр платформы показывают по-разному.
    fn paint(self, c: Color) -> Color {
        let grey = (c.r + c.g + c.b) / 3.0;
        let mix = |v: f32, cold: f32, warm: f32, dark: f32| {
            let memory = grey * cold;
            dark + (memory + (v * warm - memory) * self.warmth) * self.brightness
        };
        Color::new(
            mix(c.r, 0.85, 1.12, DARKNESS.r),
            mix(c.g, 0.95, 0.98, DARKNESS.g),
            mix(c.b, 1.30, 0.80, DARKNESS.b),
            1.0,
        )
    }
}

struct Spark {
    at: Vec2,
    speed: Vec2,
    age: f32,
    life: f32,
}

pub struct View {
    looks: HexMap<Look>,
    bodies: HashMap<u32, Vec2>,
    sparks: Vec<Spark>,
    glow: Texture2D,
    time: f32,
}

impl View {
    pub fn new() -> Self {
        Self {
            looks: HexMap::default(),
            bodies: HashMap::new(),
            sparks: Vec::new(),
            glow: glow_texture(),
            time: 0.0,
        }
    }

    pub fn body(&self, s: &Settler) -> Vec2 {
        self.bodies.get(&s.id).copied().unwrap_or_else(|| s.pos.to_plane().into())
    }

    /// `pace` — во сколько раз время мира быстрее обычного.
    pub fn update(&mut self, world: &World, dt: f32, pace: f32) {
        self.time += dt;
        let ease = 1.0 - (-6.0 * dt).exp();
        self.looks.retain(|h, _| world.tile(*h).is_some());
        for (hex, tile) in world.tiles() {
            let goal = Look::of(world, hex, tile);
            let look = self.looks.entry(hex).or_default();
            look.brightness += (goal.brightness - look.brightness) * ease;
            look.warmth += (goal.warmth - look.warmth) * ease;
        }

        let stride = 1.0 - (-9.0 * dt * pace.max(1.0)).exp();
        self.bodies.retain(|id, _| world.settlers().iter().any(|s| s.id == *id));
        for s in world.settlers() {
            let spot = Vec2::from(s.pos.to_plane()) + personal_space(s.id);
            let at = self.bodies.entry(s.id).or_insert(spot);
            *at = at.lerp(spot, stride);
        }

        for spark in &mut self.sparks {
            spark.age += dt;
            spark.at += spark.speed * dt;
            spark.speed.x += (self.time * 5.0 + spark.life * 40.0).sin() * dt * 1.5;
        }
        self.sparks.retain(|s| s.age < s.life);
        if world.lamps()[0].fuel > 0.0 && gen_range(0.0, 1.0) < dt * 14.0 {
            self.sparks.push(Spark {
                at: vec2(gen_range(-0.25, 0.25), -0.3),
                speed: vec2(gen_range(-0.4, 0.4), gen_range(-2.4, -1.2)),
                age: 0.0,
                life: gen_range(0.6, 1.8),
            });
        }
    }

    pub fn draw(&self, world: &World, camera: &Camera, hovered: Hex, selected: Option<u32>) {
        clear_background(DARKNESS);
        self.draw_ground(world, camera);
        self.draw_glow(world, camera);

        for &site in world.sites() {
            let at = camera.to_screen(site.to_plane());
            let pulse = 0.5 + 0.3 * (self.time * 3.0).sin();
            draw_poly_lines(at.x, at.y, 6, camera.zoom * 0.8, 30.0, 2.0, FLAME.with_alpha(pulse));
        }
        if world.tile(hovered).is_some() {
            let at = camera.to_screen(hovered.to_plane());
            draw_poly_lines(at.x, at.y, 6, camera.zoom, 30.0, 1.5, WHITE.with_alpha(0.25));
        }

        self.draw_standing(world, camera, selected);

        for s in &self.sparks {
            let at = camera.to_screen(s.at);
            let left = 1.0 - s.age / s.life;
            draw_circle(at.x, at.y, camera.zoom * 0.06 * left, FLAME.with_alpha(left));
        }
    }

    /// Земля одной сеткой: яркость задана в вершинах, поэтому свет плавный,
    /// а край мира растворяется во тьме.
    fn draw_ground(&self, world: &World, camera: &Camera) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let flush = |vertices: &mut Vec<Vertex>, indices: &mut Vec<u16>| {
            draw_mesh(&Mesh {
                vertices: std::mem::take(vertices),
                indices: std::mem::take(indices),
                texture: None,
            });
        };
        for (hex, tile) in world.tiles() {
            let at = camera.to_screen(hex.to_plane());
            if !camera.sees(at) {
                continue;
            }
            let color = ground(hex, tile, self.time);
            let look = self.look(hex);
            let around = hex.neighbors().map(|n| self.looks.get(&n).copied());
            let base = vertices.len() as u16;
            let mut vertex = |p: Vec2, look: Look| {
                vertices.push(Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, look.paint(color)));
            };
            vertex(at, look);
            for k in 0..6 {
                let angle = (-30.0 - 60.0 * k as f32).to_radians();
                let p = at + Vec2::from_angle(angle) * camera.zoom;
                let corner = match (around[k], around[(k + 1) % 6]) {
                    (Some(a), Some(b)) => Look {
                        brightness: (look.brightness + a.brightness + b.brightness) / 3.0,
                        warmth: (look.warmth + a.warmth + b.warmth) / 3.0,
                    },
                    _ => Look { brightness: 0.0, ..look },
                };
                vertex(p, corner);
            }
            for k in 0..6 {
                indices.extend([base, base + 1 + k, base + 1 + (k + 1) % 6]);
            }
            if vertices.len() >= HEXES_PER_MESH * 7 {
                flush(&mut vertices, &mut indices);
            }
        }
        flush(&mut vertices, &mut indices);
    }

    fn look(&self, hex: Hex) -> Look {
        self.looks.get(&hex).copied().unwrap_or_default()
    }

    /// Неровное дрожание пламени; у каждого огня своё.
    fn flicker(&self, salt: f32) -> f32 {
        let t = self.time + salt * 17.0;
        1.0 + 0.05 * (t * 9.0).sin() + 0.04 * (t * 15.7).sin() + 0.03 * (t * 4.3).sin()
    }

    fn draw_glow(&self, world: &World, camera: &Camera) {
        let halo = |at: Vec2, radius: f32, alpha: f32| {
            let size = radius * camera.zoom * 2.0;
            let p = camera.to_screen(at) - size / 2.0;
            let params = DrawTextureParams { dest_size: Some(Vec2::splat(size)), ..Default::default() };
            draw_texture_ex(&self.glow, p.x, p.y, FLAME.with_alpha(alpha), params);
        };
        for (i, lamp) in world.lamps().iter().enumerate() {
            if let Some(r) = lamp.radius() {
                halo(lamp.pos.to_plane().into(), r as f32 * self.flicker(i as f32), 0.34);
            }
        }
        for s in world.settlers().iter().filter(|s| s.torch > 0) {
            halo(self.body(s), 3.5 * self.flicker(s.id as f32 + 0.5), 0.30);
        }
    }

    /// Всё, что стоит на земле, рисуется сверху вниз, чтобы ближнее закрывало дальнее.
    fn draw_standing(&self, world: &World, camera: &Camera, selected: Option<u32>) {
        enum Thing<'a> {
            Plant(Hex, &'a Tile),
            Light(usize),
            Person(&'a Settler),
        }
        let mut things: Vec<(Vec2, Thing)> = Vec::new();
        for (hex, tile) in world.tiles() {
            if matches!(tile.terrain, Terrain::Tree | Terrain::Bush | Terrain::Rock) {
                things.push((hex.to_plane().into(), Thing::Plant(hex, tile)));
            }
        }
        for (i, lamp) in world.lamps().iter().enumerate() {
            things.push((lamp.pos.to_plane().into(), Thing::Light(i)));
        }
        for s in world.settlers() {
            things.push((self.body(s), Thing::Person(s)));
        }
        things.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));

        for (at, thing) in things {
            let p = camera.to_screen(at);
            if !camera.sees(p) {
                continue;
            }
            match thing {
                Thing::Plant(hex, tile) => self.draw_plant(p, camera.zoom, hex, tile),
                Thing::Light(0) => {
                    let lamp = &world.lamps()[0];
                    self.draw_fire(p, camera.zoom, lamp.fuel / lamp.capacity(), world.pot());
                }
                Thing::Light(i) => self.draw_lantern(p, camera.zoom, world.lamps()[i].fuel > 0.0, i),
                Thing::Person(s) => self.draw_settler(p, camera.zoom, s, selected == Some(s.id)),
            }
        }
    }

    fn draw_plant(&self, p: Vec2, z: f32, hex: Hex, tile: &Tile) {
        let look = self.look(hex);
        let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
        let p = p + vec2(roll(1) - 0.5, roll(2) - 0.5) * z * 0.3;
        // Воспоминание неподвижно: ветер есть только на свету.
        let sway = (self.time * 1.3 + roll(3) * 6.0).sin() * 0.05 * z * look.warmth;
        match tile.terrain {
            Terrain::Tree => {
                let size = z * (0.85 + 0.35 * roll(4));
                shadow(p, size * 0.5);
                let trunk = look.paint(Color::new(0.34, 0.22, 0.13, 1.0));
                draw_line(p.x, p.y, p.x, p.y - size * 0.5, size * 0.15, trunk);
                for layer in 0..3 {
                    let k = layer as f32;
                    let base = p.y - size * (0.25 + 0.38 * k);
                    let half = size * (0.56 - 0.13 * k);
                    let lean = sway * (k + 1.0) * 0.5;
                    let tip = vec2(p.x + lean * 1.6, base - size * 0.68);
                    let (left, right) = (vec2(p.x - half + lean, base), vec2(p.x + half + lean, base));
                    let green = 0.30 + 0.06 * k + 0.08 * roll(5);
                    draw_triangle(left, right, tip, look.paint(Color::new(0.10, green, 0.17, 1.0)));
                    let middle = vec2(p.x + lean, base);
                    let dark = look.paint(Color::new(0.07, green * 0.75, 0.14, 1.0));
                    draw_triangle(middle, right, tip, dark);
                }
            }
            Terrain::Bush => {
                shadow(p, z * 0.45);
                let leaf = |g| look.paint(Color::new(0.16, g, 0.15, 1.0));
                draw_circle(p.x - z * 0.22 + sway * 0.4, p.y - z * 0.14, z * 0.27, leaf(0.34));
                draw_circle(p.x + z * 0.22 + sway * 0.4, p.y - z * 0.14, z * 0.27, leaf(0.32));
                draw_circle(p.x + sway * 0.7, p.y - z * 0.30, z * 0.31, leaf(0.42));
                if tile.ripe() {
                    let berry = look.paint(Color::new(0.95, 0.20, 0.28, 1.0));
                    for (x, y) in [(-0.25, -0.18), (0.02, -0.38), (0.24, -0.20), (-0.04, -0.12), (0.14, -0.46)] {
                        draw_circle(p.x + x * z + sway * 0.6, p.y + y * z, z * 0.065, berry);
                    }
                }
            }
            Terrain::Rock => {
                let top: Vec<Vec2> = (0..7)
                    .map(|k| {
                        let angle = k as f32 / 7.0 * std::f32::consts::TAU;
                        let r = z * (0.62 + 0.28 * roll(10 + k));
                        p + vec2(angle.cos() * r, angle.sin() * r * 0.8 - z * 0.28)
                    })
                    .collect();
                let side = look.paint(Color::new(0.27, 0.26, 0.30, 1.0));
                let face = look.paint(Color::new(0.50, 0.49, 0.53, 1.0));
                let shine = look.paint(Color::new(0.62, 0.61, 0.64, 1.0));
                let center = p - vec2(0.0, z * 0.28);
                let drop = vec2(0.0, z * 0.30);
                for k in 0..7 {
                    draw_triangle(center + drop, top[k] + drop, top[(k + 1) % 7] + drop, side);
                }
                for k in 0..7 {
                    let color = if (3..6).contains(&k) { shine } else { face };
                    draw_triangle(center, top[k], top[(k + 1) % 7], color);
                }
            }
            _ => {}
        }
    }

    fn draw_fire(&self, p: Vec2, z: f32, level: f32, pot: bool) {
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            let stone = p + vec2(a.cos() * 0.58, a.sin() * 0.42) * z;
            draw_circle(stone.x, stone.y, z * 0.13, Color::new(0.42, 0.34, 0.30, 1.0));
        }
        let log = Color::new(0.30, 0.17, 0.09, 1.0);
        draw_line(p.x - z * 0.4, p.y + z * 0.12, p.x + z * 0.4, p.y - z * 0.1, z * 0.16, log);
        draw_line(p.x - z * 0.4, p.y - z * 0.1, p.x + z * 0.4, p.y + z * 0.12, z * 0.16, log);
        if level > 0.0 {
            self.flame(p, z * (0.45 + 0.6 * level.min(1.0)), 0.0);
        }
        if pot {
            let iron = Color::new(0.16, 0.14, 0.15, 1.0);
            let y = p.y - z * 0.62;
            for side in [-1.0, 1.0] {
                draw_line(p.x + side * z * 0.62, p.y, p.x, y - z * 0.5, z * 0.07, iron);
            }
            draw_line(p.x, y - z * 0.5, p.x, y, z * 0.04, iron);
            draw_ellipse(p.x, y + z * 0.06, z * 0.28, z * 0.22, 0.0, iron);
            draw_ellipse(p.x, y - z * 0.06, z * 0.24, z * 0.08, 0.0, Color::new(0.75, 0.24, 0.22, 1.0));
        }
    }

    /// Языки пламени. `size` — высота в пикселях.
    fn flame(&self, p: Vec2, size: f32, salt: f32) {
        let layers = [(1.0, EMBER), (0.68, FLAME), (0.36, Color::new(1.0, 0.95, 0.75, 1.0))];
        for (scale, color) in layers {
            for tongue in [-1.0, 1.0, 0.0] {
                let wave = (self.time * 8.0 + salt * 5.0 + tongue * 2.1 + scale * 3.0).sin();
                let height = size * scale * (if tongue == 0.0 { 1.35 } else { 0.85 } + 0.16 * wave);
                let x = p.x + tongue * size * 0.24 * scale;
                let half = size * 0.30 * scale;
                let tip = vec2(x + wave * size * 0.09, p.y - height);
                draw_triangle(vec2(x - half, p.y), vec2(x + half, p.y), tip, color);
                draw_ellipse(x, p.y, half, half * 0.6, 0.0, color);
            }
        }
    }

    fn draw_lantern(&self, p: Vec2, z: f32, lit: bool, i: usize) {
        shadow(p, z * 0.25);
        let iron = Color::new(0.26, 0.21, 0.19, 1.0);
        let top = p.y - z * 1.05;
        draw_line(p.x, p.y, p.x, top, z * 0.10, iron);
        draw_rectangle(p.x - z * 0.20, top - z * 0.36, z * 0.40, z * 0.40, iron);
        if lit {
            draw_rectangle(p.x - z * 0.14, top - z * 0.30, z * 0.28, z * 0.28, FLAME);
            self.flame(vec2(p.x, top - z * 0.06), z * 0.16, i as f32);
        }
    }

    fn draw_settler(&self, p: Vec2, z: f32, s: &Settler, selected: bool) {
        let look = Look { brightness: self.look(s.pos).brightness.max(0.35), warmth: 1.0 };
        shadow(p, z * 0.24);
        if selected {
            draw_ellipse_lines(p.x, p.y, z * 0.42, z * 0.24, 0.0, 2.0, FLAME);
        }
        let hue = (s.id as f32 * 0.618).fract();
        let cloak = look.paint(macroquad::color::hsl_to_rgb(hue, 0.45, 0.48));
        let skin = look.paint(Color::new(0.94, 0.78, 0.62, 1.0));

        if s.asleep() {
            draw_ellipse(p.x, p.y - z * 0.08, z * 0.34, z * 0.15, 0.0, cloak);
            draw_circle(p.x - z * 0.32, p.y - z * 0.12, z * 0.13, skin);
            let rise = (self.time * 0.5 + hue).fract();
            let q = p + vec2(-0.30 + rise * 0.2, -0.35 - rise * 0.5) * z;
            draw_text("z", q.x, q.y, z * 0.6, WHITE.with_alpha(1.0 - rise));
            return;
        }

        // Страх виден по дрожи.
        let shiver = s.fear as f32 / FEAR_MAX as f32 * (self.time * 45.0).sin() * 0.07;
        let walking = (self.body(s) - Vec2::from(s.pos.to_plane()) - personal_space(s.id)).length();
        let bob = (self.time * 14.0 + hue * 6.0).sin().abs() * walking.min(0.5) * 0.25;
        let p = p + vec2(shiver, -bob) * z;
        let (neck, hem) = (p.y - z * 0.52, z * 0.24);
        draw_triangle(vec2(p.x - hem, p.y), vec2(p.x + hem, p.y), vec2(p.x, neck - z * 0.12), cloak);
        draw_ellipse(p.x, p.y, hem, z * 0.08, 0.0, cloak);
        draw_circle(p.x, neck - z * 0.04, z * 0.15, skin);

        match s.carry {
            Some((Item::Wood, _)) => {
                let wood = look.paint(Color::new(0.58, 0.38, 0.20, 1.0));
                for k in 0..3 {
                    let y = p.y - z * (0.24 + 0.09 * k as f32);
                    draw_line(p.x - z * 0.30, y, p.x + z * 0.10, y - z * 0.06, z * 0.07, wood);
                }
            }
            Some((Item::Berries | Item::Stew, _)) => {
                draw_circle(p.x - z * 0.16, p.y - z * 0.22, z * 0.13, look.paint(Color::new(0.55, 0.38, 0.22, 1.0)));
                draw_circle(p.x - z * 0.16, p.y - z * 0.28, z * 0.08, look.paint(Color::new(0.95, 0.20, 0.28, 1.0)));
            }
            None => {}
        }
        if matches!(s.plan.front(), Some(Action::Chop(_) | Action::Pick(_))) && s.work > 0 {
            let swing = (self.time * 11.0).sin() * 0.7 - 0.5;
            let hand = p + vec2(z * 0.14, -z * 0.3);
            let tool = hand + Vec2::from_angle(swing) * z * 0.38;
            draw_line(hand.x, hand.y, tool.x, tool.y, z * 0.07, look.paint(LIGHTGRAY));
        }
        if s.torch > 0 {
            let hand = p + vec2(z * 0.22, -z * 0.28);
            draw_line(hand.x, hand.y, hand.x + z * 0.06, hand.y - z * 0.30, z * 0.06, BROWN);
            self.flame(hand + vec2(z * 0.06, -z * 0.28), z * 0.24, s.id as f32);
        }
    }
}

/// Чтобы люди на одном гексе не сливались в одного.
fn personal_space(id: u32) -> Vec2 {
    Vec2::from_angle(id as f32 * 2.4) * 0.34
}

fn shadow(p: Vec2, radius: f32) {
    draw_ellipse(p.x, p.y, radius, radius * 0.45, 0.0, BLACK.with_alpha(0.30));
}

fn ground(hex: Hex, tile: &Tile, time: f32) -> Color {
    let grain = 0.94 + 0.12 * noise::hash01(99, hex.q as i64, hex.r as i64, 0);
    let c = match tile.terrain {
        Terrain::Grass | Terrain::Tree => {
            let t = tile.growth as f32 / world::GROWTH_MAX as f32;
            Color::new(0.45 - 0.22 * t, 0.42 + 0.06 * t, 0.25 - 0.04 * t, 1.0)
        }
        Terrain::Bush => Color::new(0.30, 0.44, 0.22, 1.0),
        Terrain::Dirt => Color::new(0.46, 0.36, 0.26, 1.0),
        Terrain::Rock => Color::new(0.34, 0.33, 0.37, 1.0),
        Terrain::Water => {
            let (x, y) = hex.to_plane();
            // Во тьме вода застывает вместе со всем остальным.
            let t = if tile.dark_since.is_none() { time } else { 0.0 };
            let wave = 0.05 * (t * 1.6 + x * 0.9 + y * 0.6).sin();
            Color::new(0.14 + wave, 0.32 + wave, 0.54 + wave, 1.0)
        }
    };
    Color::new(c.r * grain, c.g * grain, c.b * grain, 1.0)
}

fn glow_texture() -> Texture2D {
    const SIZE: u16 = 128;
    let mut pixels = Vec::with_capacity(SIZE as usize * SIZE as usize * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = (vec2(x as f32, y as f32) + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let falloff = (1.0 - d.length()).clamp(0.0, 1.0).powi(2);
            pixels.extend([255, 255, 255, (falloff * 255.0) as u8]);
        }
    }
    let texture = Texture2D::from_rgba8(SIZE, SIZE, &pixels);
    texture.set_filter(FilterMode::Linear);
    texture
}

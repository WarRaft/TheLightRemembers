//! Всё, что видно. Мир меняется рывками по тикам, а здесь он сглаживается.

use crate::produce::Age;
use std::collections::HashMap;
use tlr_sim::rhythm::Surface;
use tlr_sim::terrain::DEEPEST;

use macroquad::prelude::*;
use macroquad::rand::gen_range;
use tlr_sim::bridge::{Bridge, Deck};
use tlr_sim::fruit::{Crop, Place as Grows, Prep, State};
use tlr_sim::moat::Moat;
use tlr_sim::odds::Law;
use tlr_sim::shade::MELT_MAX;
use tlr_sim::sound::Wave;
use tlr_sim::summons::Offering;
use tlr_sim::wood::Cut;
use tlr_sim::{
    Action, Beast, Blaze, Breed, Chore, Fallen, Furniture, Hex, HexMap, Ilk, Kiln, Lamp, Make, Matter, Mood, Mound,
    Piece, Rooter, Settler, Shade, Smoke, Tablet, Temper, Terrain, Tile, World, noise, record, sleep, world,
};

use crate::beast::{self, Trot};
use crate::figure::{self, Motion, Rest, darker};
use crate::furrow::Furrows;
use crate::melt::{Melt, Tear};
use crate::pen::{FINE, Pen, blot};
use crate::produce;
use crate::rooter;
use crate::side::Side;
use crate::soil;
use crate::tree::{self, Stand};

pub const DARKNESS: Color = Color::new(0.012, 0.012, 0.022, 1.0);
pub const FLAME: Color = Color::new(1.0, 0.72, 0.30, 1.0);
/// Путь выбранного человека и его шум; красным — когда шум мешает спать.
/// Цвет духа: такого в мире больше нет ни у чего.
pub const SPIRIT: Color = Color::new(0.62, 0.95, 0.90, 1.0);
/// На какую долю шага роюн придвигается к руке, которая его чешет.
const LEANS: f32 = 0.56;
const SLAB: Color = Color::new(0.50, 0.49, 0.50, 1.0);
/// Сколько секунд расходится круг.
const RIPPLE: f32 = 0.9;
const TRAIL: Color = Color::new(0.96, 0.90, 0.74, 1.0);
const SOUND: Color = Color::new(0.72, 0.84, 0.98, 1.0);
const HARSH: Color = Color::new(0.98, 0.40, 0.30, 1.0);
/// Между серединами соседних гексов.
const STEP: f32 = 1.732;
const EMBER: Color = Color::new(0.95, 0.36, 0.10, 1.0);
/// Гексов в секунду на плоскости: шаг симуляции занимает полсекунды.
const WALK_SPEED: f32 = 1.732 * 2.1;
/// Гексов в одном вызове отрисовки: у macroquad предел 5000 индексов.
const HEXES_PER_MESH: usize = 250;
/// Сколько языков черноты на каждой стороне гекса у кромки и из скольких звеньев каждый.
const TONGUES: usize = 3;
const TONGUE_JOINTS: usize = 5;

#[derive(Clone, Copy)]
pub struct Camera {
    pub center: Vec2,
    /// Радиус гекса в пикселях.
    pub zoom: f32,
}

impl Camera {
    pub fn to_screen(self, p: impl Into<Vec2>) -> Vec2 {
        (p.into() - self.center) * self.zoom + screen_center()
    }

    pub fn to_plane(self, p: Vec2) -> Vec2 {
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
pub struct Look {
    pub brightness: f32,
    /// 1 — живой цвет, 0 — серое воспоминание.
    pub warmth: f32,
    /// Синева прилива там, куда огонь едва достаёт.
    pub tide: f32,
    /// Чистый цвет, без приглушения.
    pub pure: bool,
}

/// На сколько приглушены краски мира: чистый цвет оставлен огню и тому, что по цвету узнают.
const MUTE: f32 = 0.34;

impl Look {
    fn of(world: &World, hex: Hex, tile: &Tile) -> Self {
        match tile.dark_since {
            None => {
                let gloom = world.gloom();
                // В затишье видно ровно до самой кромки, в прилив — только у огня.
                let light = world.light(hex).powf(0.75 + 0.75 * gloom);
                Self { brightness: 0.30 - 0.22 * gloom + 0.92 * light, warmth: 1.0, tide: gloom, pure: false }
            }
            Some(since) => {
                let left = 1.0 - (world.now() - since) as f32 / world::MEMORY_TICKS as f32;
                // Пока место помнят люди, его различает и игрок: тайного знания у них нет.
                Self { brightness: 0.11 + 0.12 * left.clamp(0.0, 1.0), warmth: 0.0, tide: 0.0, pure: false }
            }
        }
    }

    /// Для плодов, руды, лица и знаков беды: их цвет что-то значит.
    pub fn pure(self) -> Self {
        Self { pure: true, ..self }
    }

    /// Тушь контура при этом свете.
    fn ink(self) -> Color {
        self.paint(figure::INK)
    }

    /// Цвет всегда непрозрачный: полупрозрачный кадр платформы показывают по-разному.
    pub fn paint(self, c: Color) -> Color {
        let c = if self.pure { c } else { muted(c) };
        let grey = (c.r + c.g + c.b) / 3.0;
        let mix = |v: f32, cold: f32, warm: f32, dark: f32| {
            let memory = grey * cold;
            dark + (memory + (v * warm - memory) * self.warmth) * self.brightness
        };
        // В затишье свет ровнее и белее, в прилив у огня рыжий, а поодаль синий.
        let blue = self.tide * (1.0 - self.brightness).clamp(0.0, 1.0);
        let amber = self.tide - blue;
        Color::new(
            mix(c.r, 0.85, 1.04 + 0.12 * amber - 0.50 * blue, DARKNESS.r),
            mix(c.g, 0.95, 0.99 - 0.05 * amber - 0.20 * blue, DARKNESS.g),
            mix(c.b, 1.30, 0.92 - 0.20 * amber + 0.55 * blue, DARKNESS.b),
            1.0,
        )
    }
}

/// Тот же цвет, но спокойнее. Светлота прежняя.
fn muted(c: Color) -> Color {
    let luma = 0.30 * c.r + 0.59 * c.g + 0.11 * c.b;
    let mix = |v: f32| v + (luma - v) * MUTE;
    Color::new(mix(c.r), mix(c.g), mix(c.b), c.a)
}

struct Spark {
    at: Vec2,
    speed: Vec2,
    age: f32,
    life: f32,
}

#[derive(Clone, Copy)]
struct Body {
    at: Vec2,
    motion: Motion,
    seat: Seat,
}

/// Сидит ли на земле у огня. Садятся не вмиг и на короткую паузу не вскакивают.
#[derive(Clone, Copy, Default)]
struct Seat {
    down: bool,
    /// Сколько секунд мира уже хочет иначе.
    waits: f32,
}

impl Seat {
    const SIT: f32 = 0.5;
    const RISE: f32 = 1.5;
    /// Позвало дело: мелочь успевают сделать и сидя.
    const CALLED: f32 = 0.5;

    /// `stays` — вставать пока незачем.
    fn settle(&mut self, wants: bool, stays: bool, dt: f32) {
        self.waits = if wants == self.down { 0.0 } else { self.waits + dt };
        let due = match self.down {
            true if stays => Self::RISE,
            true => Self::CALLED,
            false => Self::SIT,
        };
        if self.waits >= due {
            *self = Self { down: !self.down, waits: 0.0 };
        }
    }
}

pub struct View {
    camera: Camera,
    looks: HexMap<Look>,
    bodies: HashMap<u32, Body>,
    shades: HashMap<u32, Vec2>,
    beasts: HashMap<u32, Trot>,
    rooters: HashMap<u32, Trot>,
    sparks: Vec<Spark>,
    /// Где дух только что дал о себе знать и сколько секунд назад.
    ripples: Vec<(Hex, f32)>,
    furrows: Furrows,
    /// Дворы у костров, какими они были в этот кадр.
    sides: Vec<Side>,
    /// Насколько пламя прижато к земле: примета близкого прилива.
    hush: f32,
    /// Насколько окрепла тьма, сглаженно, и как далеко ушло её шевеление у кромки.
    dread: f32,
    unrest: f32,
    glow: Texture2D,
    tear: Tear,
    time: f32,
}

impl View {
    pub fn new() -> Self {
        Self {
            camera: Camera { center: Vec2::ZERO, zoom: 1.0 },
            looks: HexMap::default(),
            shades: HashMap::new(),
            bodies: HashMap::new(),
            beasts: HashMap::new(),
            rooters: HashMap::new(),
            sparks: Vec::new(),
            ripples: Vec::new(),
            furrows: Furrows::default(),
            sides: Vec::new(),
            hush: 0.0,
            dread: 0.0,
            unrest: 0.0,
            glow: glow_texture(),
            tear: Tear::new(),
            time: 0.0,
        }
    }

    /// Дух тронул это место.
    pub fn ripple(&mut self, hex: Hex) {
        self.ripples.push((hex, 0.0));
    }

    /// Огоньки там, куда зовёт дух, и круги от его прикосновения. Видно их и в полной черноте.
    fn draw_spirit(&self, world: &World, camera: &Camera) {
        let z = camera.zoom;
        for &(hex, age) in &self.ripples {
            let (at, k) = (camera.to_screen(hex.to_plane()), age / RIPPLE);
            draw_circle_lines(at.x, at.y, z * (0.2 + 0.9 * k), 2.0, SPIRIT.with_alpha(0.8 * (1.0 - k)));
        }
        for (hearth, share) in world.rituals() {
            // Пока просят духа, искры костра уходят вверх его цветом, и чем больше людей, тем их больше.
            let at = camera.to_screen(hearth.to_plane());
            for k in 0..(4.0 + 14.0 * share) as i64 {
                let own = |salt| noise::hash01(7, k, salt, 11);
                let rise = (self.time * (0.16 + 0.12 * own(0)) + own(1)).fract();
                let sway = (self.time * 1.1 + own(2) * 6.3).sin() * 0.18;
                let p = vec2(at.x + z * ((own(3) - 0.5) * 1.1 + sway * rise), at.y - z * (0.5 + 2.6 * rise));
                let fade = (6.0 * rise).min(1.0) * (1.0 - rise);
                draw_circle(p.x, p.y, z * 0.085, SPIRIT.with_alpha(0.22 * fade));
                draw_circle(p.x, p.y, z * 0.035, SPIRIT.with_alpha(0.95 * fade));
            }
        }
        let calls = world.settlers().iter().filter_map(|s| s.summons.as_ref()).filter(|c| !c.arrived);
        for call in calls {
            let at = camera.to_screen(call.hex.to_plane());
            draw_circle(at.x, at.y - z * 0.4, z * 0.5, SPIRIT.with_alpha(0.06));
            for k in 0..3 {
                let turn = self.time * 1.4 + k as f32 * 2.1;
                let p = vec2(at.x + turn.cos() * z * 0.28, at.y - z * (0.4 + 0.12 * (turn * 1.7).sin()));
                draw_circle(p.x, p.y, z * 0.10, SPIRIT.with_alpha(0.20));
                draw_circle(p.x, p.y, z * 0.045, SPIRIT.with_alpha(0.9));
            }
        }
    }

    /// Дар лежит на плоском камне.
    fn draw_offering(&self, p: Vec2, z: f32, gift: &Offering) {
        let (look, pen) = (self.look(gift.hex), Pen::new(p, z));
        shadow(p, z * 0.30);
        pen.trace(look.ink(), |pen| {
            pen.oval(vec2(0.0, 0.04), vec2(0.30, 0.13), look.paint(SLAB));
            match gift.gift {
                tlr_sim::summons::Gift::Food(tlr_sim::Item::Fruit(f)) => {
                    produce::fruit(pen, vec2(0.0, 0.22), produce::radius(f.size), f.kind, look)
                }
                tlr_sim::summons::Gift::Charm(ore) => produce::pendant(pen, vec2(0.0, 0.36), 0.13, ore, look),
                _ => {}
            }
        });
    }

    pub fn body(&self, s: &Settler) -> Vec2 {
        self.bodies.get(&s.id).map_or_else(|| stand(s.id, s.pos), |b| b.at)
    }

    /// Над чем висят слова человека: у сидящего голова ниже.
    pub fn crown(&self, s: &Settler) -> Vec2 {
        let sunk = self.bodies.get(&s.id).map_or(0.0, |b| figure::sunk(s, b.motion));
        self.body(s) - vec2(0.0, 1.84 - sunk)
    }

    pub fn shade(&self, s: &Shade) -> Vec2 {
        self.shades.get(&s.id).copied().unwrap_or(s.pos.to_plane().into())
    }

    /// Где сейчас видно зверька.
    pub fn beast(&self, b: &Beast) -> Vec2 {
        self.beasts.get(&b.id).map_or_else(|| perch(b), |t| t.at)
    }

    /// Где сейчас видно роюна.
    pub fn rooter(&self, r: &Rooter) -> Vec2 {
        self.rooters.get(&r.id).map_or_else(|| den(r), |t| t.at)
    }

    /// `pace` — во сколько раз время мира быстрее обычного.
    pub fn update(&mut self, world: &mut World, dt: f32, pace: f32) {
        self.time += dt;
        let hush = if world.hush() { 1.0 } else { 0.0 };
        self.hush += (hush - self.hush) * (1.0 - (-1.2 * dt * pace.max(0.3)).exp());
        self.dread += (world.darkness() - self.dread) * (1.0 - (-0.5 * dt * pace.max(0.3)).exp());
        // Сильная тьма не только гуще, но и беспокойнее.
        self.unrest += dt * (0.25 + 0.75 * self.dread);
        let ease = 1.0 - (-6.0 * dt).exp();
        self.looks.retain(|h, _| world.tile(*h).is_some());
        for (hex, tile) in world.tiles() {
            let goal = Look::of(world, hex, tile);
            let look = self.looks.entry(hex).or_default();
            look.brightness += (goal.brightness - look.brightness) * ease;
            look.warmth += (goal.warmth - look.warmth) * ease;
            look.tide += (goal.tide - look.tide) * ease;
        }

        self.bodies.retain(|id, _| world.settlers().iter().any(|s| s.id == *id));
        for s in world.settlers() {
            let rest = if world.in_bed(s) {
                Rest::Bed
            } else if world.sitting(s) {
                Rest::Bench
            } else {
                Rest::Nowhere
            };
            let spot = match rest {
                Rest::Nowhere | Rest::Ground => stand(s.id, s.pos),
                // Чуть ближе к зрителю, чем мебель, чтобы рисоваться поверх.
                _ => place(world, s.pos) + vec2(0.0, 0.02),
            };
            let still = Motion { facing: 1.0, stride: 0.0, pace: 0.0, run: 0.0, haul: 0.0, rest };
            let body = self.bodies.entry(s.id).or_insert(Body { at: spot, motion: still, seat: Seat::default() });
            let left = spot - body.at;
            // Садятся, только дойдя.
            let arrived = left.length() < 0.1;
            body.motion.rest = if arrived { rest } else { Rest::Nowhere };
            // Допел или досидел вечер — тоже не вскакивает.
            let sits = world.joins_the_seated(s) || figure::grounded(s, still);
            match arrived {
                true => body.seat.settle(sits, world.stays_seated(s), dt * pace),
                false => body.seat = Seat::default(),
            }
            if body.seat.down && body.motion.rest == Rest::Nowhere {
                body.motion.rest = Rest::Ground;
            }
            // Ровный шаг; отстав, тело догоняет.
            let running = world.running(s);
            let run = if running { world.law(Law::RunPace) } else { 1.0 };
            let speed = WALK_SPEED * run * (1.0 + (left.length() - 2.0).max(0.0)) * pace;
            let step = left.clamp_length_max(speed * dt);
            body.at += step;
            // Бегут широким шагом: ноги мелькают ненамного чаще.
            body.motion.stride += step.length() * (1.0 - 0.4 * body.motion.run);
            // Волокут спиной вперёд: лицом человек к свету, прочь от тени.
            let captor =
                world.gripped(s.id).map(|x| self.shades.get(&x.id).copied().unwrap_or(x.pos.to_plane().into()));
            let turn = captor.map_or(step.x, |at| body.at.x - at.x);
            // Тень почти над ним или под ним — не вертится.
            if turn.abs() > if captor.is_some() { 0.2 } else { 0.002 } {
                body.motion.facing = turn.signum();
            }
            let hauled = if captor.is_some() { 1.0 } else { 0.0 };
            body.motion.haul += (hauled - body.motion.haul) * (1.0 - (-9.0 * dt).exp());
            if captor.is_some() {
                let hex = Hex::from_plane(body.at.x, body.at.y);
                self.furrows.drag(s.id, body.at, world.takes_marks(hex));
            } else {
                self.furrows.release(s.id);
            }
            let walking = if captor.is_some() {
                0.0
            } else if step.length() > 0.2 * speed * dt && pace > 0.0 {
                1.0
            } else {
                0.0
            };
            body.motion.pace += (walking - body.motion.pace) * (1.0 - (-10.0 * dt).exp());
            let rush = if running { walking } else { 0.0 };
            body.motion.run += (rush - body.motion.run) * (1.0 - (-7.0 * dt).exp());
        }
        let keeps = world.law(Law::FurrowKeeps) / tlr_sim::world::TICKS_PER_SECOND as f32;
        let known = |p: Vec2| world.tile(Hex::from_plane(p.x, p.y)).is_some();
        self.furrows.settle(dt * pace / keeps, |id| world.gripped(id).is_some(), known);
        let glide = 1.0 - (-5.0 * dt * pace.max(0.5)).exp();
        self.shades.retain(|id, _| world.shades().iter().any(|s| s.id == *id));
        for s in world.shades() {
            let spot = Vec2::from(s.pos.to_plane());
            let at = self.shades.entry(s.id).or_insert(spot);
            *at = at.lerp(spot, glide);
        }

        self.beasts.retain(|id, _| world.beasts().iter().any(|b| b.id == *id));
        for b in world.beasts() {
            let spot = perch(b);
            let trot = self.beasts.entry(b.id).or_insert(Trot { at: spot, facing: 1.0, stride: 0.0, moving: false });
            // Спешит — вдвое с лишним быстрее.
            trot.follow(spot, 1.732 * if b.mood == Mood::Flees { 5.0 } else { 2.0 }, dt * pace);
        }

        self.rooters.retain(|id, _| world.rooters().iter().any(|r| r.id == *id));
        for r in world.rooters() {
            // К тому, кто его чешет, он приваливается боком.
            let scratches = |s: &&Settler| s.work > 0 && s.plan.front() == Some(&Action::Scratch(r.id));
            let hand = world.settlers().iter().find(scratches).and_then(|s| self.bodies.get(&s.id)).map(|b| b.at);
            let spot = hand.map_or(den(r), |at| den(r).lerp(at, LEANS));
            let trot = self.rooters.entry(r.id).or_insert(Trot { at: spot, facing: 1.0, stride: 0.0, moving: false });
            let gait = if matches!(r.temper, Temper::Flees | Temper::Charges) { 3.4 } else { 1.45 };
            trot.follow(spot, 1.732 * gait, dt * pace);
            if let Some(at) = hand {
                trot.facing = if at.x > trot.at.x { -1.0 } else { 1.0 };
            }
            // Грозит и бросается, глядя на того, кто подошёл.
            if r.temper == Temper::Bristles
                && let Some(s) = world.settlers().iter().min_by_key(|s| (s.pos.distance(r.pos), s.id))
            {
                let left = self.bodies.get(&s.id).map_or(0.0, |b| b.at.x - trot.at.x);
                trot.facing = if left < 0.0 { -1.0 } else { 1.0 };
            }
        }

        for spark in &mut self.sparks {
            spark.age += dt;
            spark.at += spark.speed * dt;
            spark.speed.x += (self.time * 5.0 + spark.life * 40.0).sin() * dt * 1.5;
        }
        self.sparks.retain(|s| s.age < s.life);
        self.ripples.iter_mut().for_each(|r| r.1 += dt);
        self.ripples.retain(|r| r.1 < RIPPLE);
        self.sides = Side::all(world);
        for side in &self.sides {
            let sparks = match side.blaze {
                Blaze::Out => 0.0,
                Blaze::Embers => 1.5,
                Blaze::Low => 5.0,
                Blaze::Steady => 14.0,
                Blaze::High => 60.0,
            };
            if gen_range(0.0, 1.0) < dt * sparks {
                self.sparks.push(Spark {
                    at: Vec2::from(side.pos.to_plane()) + vec2(gen_range(-0.25, 0.25), -0.3),
                    speed: vec2(gen_range(-0.4, 0.4), gen_range(-2.4, -1.2)),
                    age: 0.0,
                    life: gen_range(0.6, 1.8),
                });
            }
        }
    }

    pub fn draw(&mut self, world: &World, camera: &Camera, hovered: Hex, selected: Option<u32>) {
        clear_background(DARKNESS);
        self.camera = *camera;
        self.draw_ground(world, camera);
        self.draw_furrows(world, camera);
        self.draw_glow(world, camera);
        self.draw_edge(world, camera);

        for &site in world.sites() {
            let at = camera.to_screen(site.to_plane());
            let pulse = 0.5 + 0.3 * (self.time * 3.0).sin();
            draw_poly_lines(at.x, at.y, 6, camera.zoom * 0.8, 30.0, 2.0, SPIRIT.with_alpha(pulse));
        }
        for &(hex, chore) in world.chores() {
            let at = camera.to_screen(hex.to_plane());
            let pulse = 0.6 + 0.3 * (self.time * 3.0).sin();
            let c = SPIRIT;
            draw_poly_lines(at.x, at.y, 6, camera.zoom * 0.8, 30.0, 2.0, c.with_alpha(pulse));
            // Стрелка вниз — выкопать, вверх — уложить.
            let up = if chore == Chore::Dig { -1.0 } else { 1.0 };
            let pen = Pen::new(at, camera.zoom);
            pen.limb(vec2(0.0, -0.20 * up), vec2(0.0, 0.10 * up), 0.08, c.with_alpha(pulse));
            let head = [vec2(-0.18, 0.06 * up), vec2(0.18, 0.06 * up), vec2(0.0, 0.32 * up)];
            pen.shape(&head, c.with_alpha(pulse));
        }
        if world.tile(hovered).is_some() {
            let at = camera.to_screen(hovered.to_plane());
            draw_poly_lines(at.x, at.y, 6, camera.zoom, 30.0, 1.5, WHITE.with_alpha(0.25));
        }

        let chosen = world.settlers().iter().find(|s| Some(s.id) == selected);
        if let Some(s) = chosen {
            self.draw_route(world, camera, s);
            self.draw_sound(world, camera, s);
        }
        self.draw_knocks(world, camera);
        self.draw_standing(world, camera, selected);
        self.draw_sips(world, camera);
        self.draw_spirit(world, camera);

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
            draw_mesh(&Mesh { vertices: std::mem::take(vertices), indices: std::mem::take(indices), texture: None });
        };
        for (hex, tile) in world.tiles() {
            let at = camera.to_screen(hex.to_plane());
            if !camera.sees(at) {
                continue;
            }
            let color = ground(hex, tile, world.depth(hex), self.time);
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
                        ..look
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

    fn draw_furrows(&self, world: &World, camera: &Camera) {
        for f in self.furrows.iter() {
            let at = f.middle();
            let hex = Hex::from_plane(at.x, at.y);
            let Some(tile) = world.tile(hex).filter(|_| camera.sees(camera.to_screen(at))) else { continue };
            let look = self.look(hex);
            // У края мира земля темнеет, и след темнеет вместе с ней.
            let whole = hex.neighbors().iter().all(|n| world.tile(*n).is_some());
            let look = Look { brightness: look.brightness * if whole { 1.0 } else { 0.5 }, ..look };
            let soil = ground(hex, tile, None, self.time);
            // Под дёрном темнее, чем сам дёрн.
            let cut = figure::darker(CUT, 0.62);
            f.draw(|p| camera.to_screen(p), camera.zoom, look.paint(soil), look.paint(cut));
        }
    }

    /// Чем сильнее тьма, тем гуще чернота у кромки света: наползает на неё языками и шевелится.
    /// Голодную тьму ничто не выдаёт, а сколько в ней силы, людям и игроку видно только так.
    fn draw_edge(&self, world: &World, camera: &Camera) {
        if self.dread < 0.02 {
            return;
        }
        let lit = |h: Hex| world.tile(h).is_some_and(|t| t.dark_since.is_none());
        let ink = |p: Vec2, a: f32| Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, DARKNESS.with_alpha(a));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for (hex, _) in world.tiles().filter(|(h, _)| lit(*h)) {
            let at = camera.to_screen(hex.to_plane());
            if !camera.sees(at) {
                continue;
            }
            // Яркий огонь держит её дальше.
            let hold = 1.0 - 0.6 * world.light(hex).min(1.0);
            for next in hex.neighbors().into_iter().filter(|&n| !lit(n)) {
                let inward = (at - camera.to_screen(next.to_plane())) / STEP;
                let (edge, side) = (at - inward * STEP / 2.0, inward.perp());
                for k in 0..TONGUES {
                    let salt = noise::hash(k as u64, hex.q as i64, hex.r as i64, next.q as i64 * 64 + next.r as i64);
                    let wave = |n: f32| noise::value3(salt, self.unrest * n, 0.0, n);
                    let root = edge + side * ((k as f32 + 0.5) / TONGUES as f32 - 0.5);
                    let long = self.dread * hold * (0.6 + 3.2 * wave(1.3).powi(2));
                    let sway = (wave(0.9) - 0.5) * 1.8 * self.dread;
                    let base = vertices.len() as u16;
                    for j in 0..=TONGUE_JOINTS {
                        let t = j as f32 / TONGUE_JOINTS as f32;
                        let spine = root + inward * long * t + side * sway * t * t;
                        let half = side * 0.42 * (1.0 - t * t);
                        let dense = (0.45 + 0.55 * self.dread) * (1.0 - t * t);
                        vertices.extend([ink(spine - half, 0.0), ink(spine, dense), ink(spine + half, 0.0)]);
                    }
                    for j in 0..TONGUE_JOINTS as u16 {
                        let b = base + 3 * j;
                        indices.extend([
                            b,
                            b + 1,
                            b + 3,
                            b + 1,
                            b + 4,
                            b + 3,
                            b + 1,
                            b + 2,
                            b + 4,
                            b + 2,
                            b + 5,
                            b + 4,
                        ]);
                    }
                }
            }
            if indices.len() > 3_000 {
                let (vertices, indices) = (std::mem::take(&mut vertices), std::mem::take(&mut indices));
                draw_mesh(&Mesh { vertices, indices, texture: None });
            }
        }
        draw_mesh(&Mesh { vertices, indices, texture: None });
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
        let gloom = world.gloom();
        let tinted = |at: Vec2, radius: f32, tint: Color| {
            let size = radius * camera.zoom * 2.0;
            let p = camera.to_screen(at) - size / 2.0;
            let params = DrawTextureParams { dest_size: Some(Vec2::splat(size)), ..Default::default() };
            draw_texture_ex(&self.glow, p.x, p.y, tint, params);
        };
        let halo = |at: Vec2, radius: f32, alpha: f32| tinted(at, radius, FLAME.with_alpha(alpha));
        // Холодный свет не дрожит, а медленно дышит. Гнилушка на груди заметна, только когда рядом нет огня.
        let breath = 0.9 + 0.1 * (self.time * 0.8).sin();
        for (hex, _) in world.tiles().filter(|(h, t)| t.glows() && world.light(*h) > 0.0) {
            tinted(hex.to_plane().into(), 0.9, produce::COLD.with_alpha(0.30 * breath));
        }
        for h in world.hoards().iter().filter(|h| h.glowing() > 0.0 && world.light(h.pos) > 0.0) {
            tinted(h.pos.to_plane().into(), 0.9, produce::COLD.with_alpha(0.35 * h.glowing() * breath));
        }
        for s in world.settlers().iter().filter(|s| s.foxfire > 0 && s.torch == 0 && !world.is_safe(s.pos)) {
            tinted(self.body(s), 1.9, produce::COLD.with_alpha(0.75 * breath));
        }
        for (i, lamp) in world.lamps().iter().enumerate() {
            if let Some(r) = lamp.radius(gloom) {
                halo(lamp.pos.to_plane().into(), r as f32 * self.flicker(i as f32), 0.20 + 0.20 * gloom);
            }
        }
        for s in world.settlers().iter().filter(|s| s.torch > 0) {
            // Фитиль горит ровнее палки, и света от него меньше.
            let sway = if s.lamp.is_some() { 1.0 } else { self.flicker(s.id as f32 + 0.5) };
            halo(self.body(s), (s.glow() as f32 - 0.5) * sway, 0.30);
        }
    }

    /// Огни, которые кладут тени: где на экране, докуда достают и как дрожат.
    fn fires(&self, world: &World, camera: &Camera) -> Vec<Fire> {
        let gloom = world.gloom();
        let lamps = world.lamps().iter().enumerate().filter_map(|(i, lamp)| {
            let reach = lamp.radius(gloom)? as f32 * camera.zoom;
            let at: Vec2 = lamp.pos.to_plane().into();
            Some(Fire { at: camera.to_screen(at), reach, sway: self.flicker(i as f32), carried: false })
        });
        let torches = world.settlers().iter().filter(|s| s.torch > 0).map(|s| {
            let sway = if s.lamp.is_some() { 1.0 } else { self.flicker(s.id as f32 + 0.5) };
            Fire {
                at: camera.to_screen(self.body(s)),
                reach: (s.glow() as f32 - 0.5) * camera.zoom,
                sway,
                carried: true,
            }
        });
        lamps.chain(torches).collect()
    }

    /// Тень дерева от каждого огня, что до него достаёт: чем дальше огонь, тем она длиннее и бледнее,
    /// и дрожит вместе с пламенем. Где огня нет, нет и тени.
    /// Притаившаяся тень изображает только одну — от самого яркого из неподвижных огней, и та не дрожит
    /// и не поворачивается за проходящим факелом.
    fn tree_shadows(&self, p: Vec2, z: f32, hex: Hex, tile: &Tile, fires: &[Fire], lurker: bool) {
        let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
        // То же место и тот же рост, что и у самого дерева.
        let p = p + vec2(roll(1) - 0.5, roll(2) - 0.5) * z * 0.3;
        let size = z * (1.35 + 0.5 * roll(4));
        let far = |fire: &Fire| fire.far(p, z);
        let fake = lurker.then(|| {
            let still = fires.iter().filter(|f| !f.carried);
            let fire = still.min_by(|a, b| far(a).total_cmp(&far(b)))?;
            Some(Fire { reach: fire.reach.max((p - fire.at).length() * 1.25), sway: 1.0, ..*fire })
        });
        let fake: Vec<Fire> = fake.flatten().into_iter().collect();
        for fire in if lurker { &fake[..] } else { fires } {
            let Some(Cast { dir, long, dark }) = fire.cast(p, z) else { continue };
            tree::cast(p, dir, long, size, tile, dark);
        }
    }

    /// Скалы и кусты низкие, и тень у них короткая, но кладёт её тот же огонь.
    fn low_shadows(&self, p: Vec2, z: f32, tile: &Tile, fires: &[Fire]) {
        let (half, tall, foot) = if tile.terrain == Terrain::Rock { (0.72, 0.85, 0.0) } else { (0.44, 0.60, 0.02) };
        for Cast { dir, long, dark } in fires.iter().filter_map(|f| f.cast(p, z)) {
            tree::cast_low(p + vec2(0.0, foot * z), dir, long, half * z, tall * z, dark * 0.9);
        }
    }

    /// С какой стороны на это место светят огни. Где огня нет, свет ровный, чуть слева.
    fn facing(p: Vec2, z: f32, fires: &[Fire]) -> Vec2 {
        const SKY: f32 = 0.25;
        let (mut sum, mut total) = (vec2(-0.6, 0.0) * SKY, SKY);
        for fire in fires {
            let near = 1.0 - fire.far(p, z);
            if near > 0.0 {
                sum += (fire.at - p).normalize_or_zero() * near;
                total += near;
            }
        }
        sum / total
    }

    /// Тень человека от каждого огня, что до него достаёт, по тому же закону, что и у деревьев.
    /// У лежащего длинной тени нет. Кого стирает тьма, у того и тень бледнеет.
    fn person_shadows(&self, p: Vec2, z: f32, s: &Settler, fires: &[Fire]) {
        let Some(body) = self.bodies.get(&s.id) else { return };
        if s.asleep() || body.motion.rest == Rest::Bed {
            return;
        }
        let left = Melt::of(s).shadow;
        for Cast { dir, long, dark } in fires.iter().filter_map(|f| f.cast(p, z)) {
            // Земля видна под углом, и поперёк взгляда тень сплющена.
            let side = dir.perp() * vec2(1.0, 0.6) * z;
            figure::cast(p, dir * long * figure::TALL * z, side, s, body.motion, BLACK.with_alpha(dark * left));
        }
    }

    /// Куда идёт выбранный: дорога под ногами и остановки, намеченные дальше.
    fn draw_route(&self, world: &World, camera: &Camera, s: &Settler) {
        let (steps, stops) = world.route(s);
        let at = |h: &Hex| camera.to_screen(h.to_plane());
        let (thick, mut from) = ((camera.zoom * 0.07).max(2.0), camera.to_screen(self.body(s)));
        // Штрихи ползут в ту сторону, куда идёт человек.
        let dashes = |from: Vec2, to: Vec2, gone: f32, alpha: f32| {
            let (length, dash) = (from.distance(to), camera.zoom * 0.5);
            let along = (to - from).normalize_or_zero();
            let mut x = -((gone - self.time * camera.zoom * 1.1).rem_euclid(dash));
            while x < length {
                let (a, b) = (x.max(0.0), (x + dash * 0.6).min(length));
                if b > a {
                    let (a, b) = (from + along * a, from + along * b);
                    draw_line(a.x, a.y, b.x, b.y, thick, TRAIL.with_alpha(alpha));
                }
                x += dash;
            }
        };
        let mut gone = 0.0;
        for to in steps.iter().map(at) {
            dashes(from, to, gone, 0.75);
            (gone, from) = (gone + from.distance(to), to);
        }
        let last = stops.last().or(steps.last());
        for to in stops.iter().map(at) {
            dashes(from, to, gone, 0.30);
            (gone, from) = (gone + from.distance(to), to);
        }
        if let Some(end) = last.map(at) {
            let r = camera.zoom * (0.30 + 0.05 * (self.time * 4.0).sin());
            draw_circle_lines(end.x, end.y, r, thick, TRAIL.with_alpha(0.8));
            draw_circle(end.x, end.y, camera.zoom * 0.09, TRAIL.with_alpha(0.8));
        }
    }

    /// Волны шума: свои, а заодно и чужие, которые до выбранного долетают.
    fn draw_sound(&self, world: &World, camera: &Camera, s: &Settler) {
        for o in world.settlers() {
            let din = o.din();
            let own = o.id == s.id;
            if din == 0 {
                continue;
            }
            let reach = din as f32 + 0.5;
            if !own && o.pos.distance(s.pos) > din + 2 {
                continue;
            }
            // С запасом: кромка лежит на гексах, чьи середины уже чуть дальше.
            let wave = world.wave(o.pos, reach + 1.0);
            if !own && wave.ears.get(&s.pos).is_none_or(|e| sleep::carries(din, e.0) == 0.0) {
                continue;
            }
            let hurts = if own { world.disturbs(s) } else { s.asleep() };
            let color = if hurts { HARSH } else { SOUND };
            let strength = if own { 1.0 } else { 0.6 };
            // Кромка, за которой уже не слышно.
            front(camera, &wave, reach, 2.0, color.with_alpha(0.30 * strength));
            for k in 0..3 {
                let t = (self.time * 0.45 + k as f32 / 3.0).fract();
                let alpha = 0.70 * (1.0 - t) * strength;
                front(camera, &wave, reach * (0.06 + 0.94 * t), 3.5, color.with_alpha(alpha));
            }
        }
    }

    /// Круги от стука колотушки.
    fn draw_knocks(&self, world: &World, camera: &Camera) {
        for s in world.settlers().iter().filter(|s| s.work > 0 && s.plan.front() == Some(&Action::Knock)) {
            let at = camera.to_screen(self.body(s));
            for k in 0..3 {
                let t = (self.time * 1.1 + k as f32 / 3.0).fract();
                let r = camera.zoom * (0.5 + 3.5 * t);
                draw_ellipse_lines(at.x, at.y, r, r * 0.5, 0.0, 2.5, FLAME.with_alpha(0.45 * (1.0 - t)));
            }
        }
    }

    /// Свет, который тени тянут из ламп.
    fn draw_sips(&self, world: &World, camera: &Camera) {
        for s in world.shades() {
            let Some(lamp) = s.drinks else { continue };
            let from = Vec2::from(lamp.to_plane()) - vec2(0.0, 1.2);
            let to = self.shade(s) - vec2(0.0, 0.7);
            for k in 0..16 {
                let t = (self.time * 0.35 + k as f32 / 16.0).fract();
                let wave =
                    ((t * 9.0 + self.time * 2.0).sin() * 0.22 - (t * std::f32::consts::PI).sin() * 0.8) * (1.0 - t * t);
                let at = camera.to_screen(from.lerp(to, t) + vec2(0.0, wave * t.sqrt()));
                draw_circle(at.x, at.y, camera.zoom * (0.085 - 0.05 * t), FLAME.with_alpha(0.9 - 0.4 * t));
            }
        }
    }

    /// Всё, что стоит на земле, рисуется сверху вниз, чтобы ближнее закрывало дальнее.
    fn draw_standing(&self, world: &World, camera: &Camera, selected: Option<u32>) {
        enum Thing<'a> {
            Plant(Hex, &'a Tile),
            Light(usize),
            Fire(&'a Side, f32),
            Kiln(&'a Kiln, bool),
            Mound(&'a Mound, Smoke),
            Pit(Hex, &'a [(tlr_sim::Fruit, u32)]),
            Furniture(&'a Furniture),
            Grave(Hex, &'a Fallen),
            Body(&'a tlr_sim::Body),
            Tablet(&'a Tablet),
            Gift(&'a Offering),
            Bell(&'a tlr_sim::Bell),
            Hoard(&'a tlr_sim::Hoard),
            Lining(Hex),
            Den(Hex),
            Cache(&'a tlr_sim::beast::Cache),
            Scrap(&'a tlr_sim::beast::Scrap),
            Treat(&'a tlr_sim::Treat),
            Beast(&'a Beast),
            Heap(&'a tlr_sim::rooter::Heap),
            Bait(&'a tlr_sim::Bait),
            Rut(&'a tlr_sim::rooter::Rut),
            Tilth(Hex, f32),
            /// Плетень: дальняя сторона или ближняя.
            Fence(&'a tlr_sim::Fence, bool),
            Lair(Hex),
            Rooter(&'a Rooter),
            Person(&'a Settler),
            Shade(&'a Shade),
        }
        let mut things: Vec<(Vec2, Thing)> = Vec::new();
        let fires = self.fires(world, camera);
        for (hex, tile) in world.tiles() {
            if tile.terrain.open() {
                self.draw_cover(camera, hex, tile);
            }
            if let Some(depth) = world.depth(hex) {
                self.draw_water(camera, hex, depth, &fires);
                if world.still(hex) {
                    self.draw_scum(camera, hex, depth);
                }
            }
            if tile.dug {
                self.draw_banks(world, camera, hex);
            } else if world.depth(hex).is_some_and(|d| d > 0) {
                self.draw_shore(world, camera, hex);
            }
            if !tile.terrain.open() && tile.terrain != Terrain::Water
                || tile.crop.is_some()
                || tile.herb().is_some()
                || tile.pelts > 0
                || tile.logs > 0
                || !tile.heap.is_empty()
            {
                things.push((hex.to_plane().into(), Thing::Plant(hex, tile)));
            }
        }
        // Края и мосты лежат поверх соседних гексов, поэтому только когда готова вся земля.
        for (hex, tile) in world.tiles() {
            self.draw_fringe(world, camera, hex, tile);
        }
        for (hex, tile) in world.tiles() {
            if let Some(bridge) = tile.bridge {
                self.draw_bridge(camera, hex, bridge);
            }
        }
        for (i, lamp) in world.lamps().iter().enumerate() {
            let side = self.sides.iter().find(|s| lamp.fire && s.pos == lamp.pos);
            let thing = side.map_or(Thing::Light(i), |s| Thing::Fire(s, lamp.fuel / lamp.capacity()));
            things.push((lamp.pos.to_plane().into(), thing));
        }
        for yard in world.yards() {
            let Some(side) = self.sides.iter().find(|s| s.pos == yard.pos) else { continue };
            things.extend(yard.kiln.iter().map(|k| (k.pos.to_plane().into(), Thing::Kiln(k, side.coaled))));
            things.extend(yard.mound.iter().map(|m| (m.pos.to_plane().into(), Thing::Mound(m, side.smoke))));
            // Яма — в земле: кто стоит на том же месте, тот перед ней.
            let pit = side.pit.iter().map(|(h, f)| (Vec2::from(h.to_plane()) + vec2(0.0, -0.4), Thing::Pit(*h, f)));
            things.extend(pit);
        }
        for f in world.furniture() {
            things.push((place(world, f.pos), Thing::Furniture(f)));
        }
        for f in world.fallen() {
            if let Some(hex) = f.grave {
                things.push((hex.to_plane().into(), Thing::Grave(hex, f)));
            }
        }
        for b in world.bodies() {
            things.push((b.pos.to_plane().into(), Thing::Body(b)));
        }
        for t in world.tablets() {
            things.push((t.pos.to_plane().into(), Thing::Tablet(t)));
        }
        for o in world.offerings() {
            things.push((o.hex.to_plane().into(), Thing::Gift(o)));
        }
        for h in world.linings() {
            things.push((Vec2::from(h.to_plane()) + vec2(0.0, -0.3), Thing::Lining(h)));
        }
        for h in world.hoards().iter().filter(|h| h.remembered() || world.loose_soil(h) > 0.0 || h.glowing() > 0.0) {
            things.push((Vec2::from(h.pos.to_plane()) + vec2(0.0, -0.3), Thing::Hoard(h)));
        }
        for b in world.bells() {
            things.push((b.pos.to_plane().into(), Thing::Bell(b)));
        }
        for d in world.dens() {
            // Устье перед кустом, а сам зверёк перед устьем.
            things.push((Vec2::from(d.pos.to_plane()) + vec2(0.0, 0.05), Thing::Den(d.pos)));
        }
        for c in world.caches().iter().filter(|c| world.loose_cache(c) > 0.0) {
            things.push((strewn(c.pos, 3) + vec2(0.0, -0.1), Thing::Cache(c)));
        }
        for s in world.scraps() {
            things.push((strewn(s.pos, 5 + s.since as i64), Thing::Scrap(s)));
        }
        for t in world.treats() {
            things.push((Vec2::from(t.pos.to_plane()) + vec2(0.18, 0.04), Thing::Treat(t)));
        }
        for b in world.baits() {
            things.push((Vec2::from(b.pos.to_plane()) + vec2(0.0, 0.02), Thing::Bait(b)));
        }
        for h in world.heaps() {
            things.push((Vec2::from(h.pos.to_plane()) + vec2(0.0, 0.02), Thing::Heap(h)));
        }
        for r in world.ruts() {
            // Комья лежат на земле: кто стоит на том же месте, тот перед ними.
            things.push((Vec2::from(r.pos.to_plane()) + vec2(0.0, -0.45), Thing::Rut(r)));
        }
        for (hex, tile) in world.tiles() {
            let loose = world.crumbly(tile);
            // Пока лежат комья из-под рыла, борозд под ними не видно.
            if loose > 0.0 && world.ruts().iter().all(|r| r.pos != hex) {
                things.push((Vec2::from(hex.to_plane()) + vec2(0.0, -0.46), Thing::Tilth(hex, loose)));
            }
        }
        for f in world.fences() {
            // Грядка внутри: дальние жерди за ней, ближние перед ней.
            things.push((Vec2::from(f.pos.to_plane()) + vec2(0.0, -0.42), Thing::Fence(f, false)));
            things.push((Vec2::from(f.pos.to_plane()) + vec2(0.0, 0.42), Thing::Fence(f, true)));
        }
        for r in world.rooters() {
            things.push((Vec2::from(r.home.to_plane()) + vec2(0.0, 0.06), Thing::Lair(r.home)));
            things.push((self.rooter(r), Thing::Rooter(r)));
        }
        for b in world.beasts().iter().filter(|b| !b.hidden()) {
            things.push((self.beast(b), Thing::Beast(b)));
        }
        // Притаившуюся не видно: её выдаёт только тень дерева, которая лежит не так.
        for s in world.shades().iter().filter(|s| !s.hidden()) {
            things.push((self.shade(s), Thing::Shade(s)));
        }
        for s in world.settlers() {
            things.push((self.body(s), Thing::Person(s)));
        }
        things.sort_by(|a, b| a.0.y.total_cmp(&b.0.y).then(a.0.x.total_cmp(&b.0.x)));

        // Тени деревьев и людей лежат на земле, под всем остальным: от каждого огня своя.
        for (at, thing) in &things {
            let p = camera.to_screen(*at);
            if let Thing::Plant(hex, tile) = thing
                && tile.terrain == Terrain::Tree
                && !tile.young
                && camera.sees(p)
            {
                let lurker = world.shades().iter().any(|s| s.hidden() && s.pos == *hex);
                self.tree_shadows(p, camera.zoom, *hex, tile, &fires, lurker);
            }
            if let Thing::Plant(_, tile) = thing
                && matches!(tile.terrain, Terrain::Rock | Terrain::Bush)
                && !tile.young
                && camera.sees(p)
            {
                self.low_shadows(p, camera.zoom, tile, &fires);
            }
            if let Thing::Person(s) = thing
                && camera.sees(p)
            {
                self.person_shadows(p, camera.zoom, s, &fires);
            }
        }

        for (at, thing) in things {
            let p = camera.to_screen(at);
            if !camera.sees(p) {
                continue;
            }
            match thing {
                Thing::Plant(hex, tile) => {
                    let light = Self::facing(p, camera.zoom, &fires);
                    self.draw_plant(p, camera.zoom, hex, tile, light);
                }
                Thing::Fire(side, level) => {
                    let (pen, look) = (Pen::new(p, camera.zoom), self.look(side.pos));
                    // Жердь с травой стоит за огнём.
                    if !side.hanging.is_empty() {
                        pen.trace(look.ink(), |pen| produce::line(pen, vec2(0.0, 0.42), &side.hanging, look));
                    }
                    self.draw_fire(p, camera.zoom, level, side);
                    self.draw_crockery(world, p, camera.zoom, side);
                    // Палки стоят вокруг огня и склоняются к нему.
                    for vat in &side.vats {
                        // У тёплого бока, в самых углях или поодаль, в тени.
                        let far = [1.16, 0.40, 1.62][vat.ways[1] as usize % 3];
                        let x = if vat.slot == 0 { far } else { -far };
                        let y = if vat.ways[1] == 1 { -0.34 } else { -0.30 };
                        pen.trace(look.ink(), |pen| produce::vat(pen, vec2(x, y), vat, self.time, look));
                    }
                    for tub in &side.tubs {
                        let x = if tub.slot == 0 { 0.58 } else { -0.58 };
                        pen.trace(look.ink(), |pen| produce::tub(pen, vec2(x, -0.84), tub, self.time, look));
                    }
                    for rack in &side.racks {
                        let x = [-0.92, 0.92, -0.66, 0.66][rack.slot as usize % 4];
                        let y = if rack.slot < 2 { 0.02 } else { -0.50 };
                        pen.trace(look.ink(), |pen| produce::rack(pen, vec2(x, y), -x.signum(), rack, look));
                    }
                    for a in &side.airing {
                        let x = [-0.92, 0.92, -0.66, 0.66][a.slot as usize % 4];
                        let y = if a.slot < 2 { 0.02 } else { -0.50 };
                        pen.trace(look.ink(), |pen| produce::airing(pen, vec2(x, y), -x.signum(), a, self.time, look));
                    }
                }
                Thing::Light(i) => self.draw_lamp(p, camera.zoom, &world.lamps()[i], i),
                Thing::Kiln(kiln, coaled) => self.draw_kiln(coaled, p, camera.zoom, kiln),
                Thing::Mound(mound, smoke) => self.draw_mound(smoke, p, camera.zoom, mound),
                Thing::Pit(hex, fruit) => {
                    let look = self.look(hex);
                    let pen = Pen::new(camera.to_screen(hex.to_plane()), camera.zoom);
                    pen.trace(look.ink(), |pen| produce::pit(pen, fruit, look));
                }
                Thing::Lining(hex) => {
                    let Some(top) = world.tile(hex).and_then(|t| t.top()) else { continue };
                    let (look, pen) = (self.look(hex), Pen::new(camera.to_screen(hex.to_plane()), camera.zoom));
                    pen.trace(look.ink(), |pen| produce::lined_pit(pen, top, look));
                }
                Thing::Hoard(h) => {
                    let Some(top) = world.tile(h.pos).and_then(|t| t.top()) else { continue };
                    let (look, pen) = (self.look(h.pos), Pen::new(camera.to_screen(h.pos.to_plane()), camera.zoom));
                    let loose = world.loose_soil(h);
                    if h.lined() {
                        pen.trace(look.ink(), |pen| produce::bark_edges(pen, look));
                    }
                    pen.trace(look.ink(), |pen| produce::hoard(pen, top, loose, h.remembered(), look));
                    produce::ground_glow(&pen, h.glowing());
                }
                Thing::Den(hex) => {
                    let (look, pen) = (self.look(hex), Pen::new(camera.to_screen(hex.to_plane()), camera.zoom));
                    beast::den(&pen, look);
                }
                Thing::Cache(c) => {
                    let pen = Pen::new(camera.to_screen(strewn(c.pos, 3)), camera.zoom);
                    beast::cache(&pen, world.loose_cache(c), self.look(c.pos));
                }
                Thing::Scrap(s) => beast::scrap(&Pen::new(p, camera.zoom), s.kind, self.look(s.pos)),
                Thing::Treat(t) => {
                    let pen = Pen::new(p, camera.zoom);
                    produce::fruit(&pen, vec2(0.0, 0.05), 0.07, t.fruit.kind, self.look(t.pos));
                }
                Thing::Beast(b) => {
                    let Some(&trot) = self.beasts.get(&b.id) else { continue };
                    let look = self.look(Hex::from_plane(at.x, at.y));
                    let pen = Pen { flip: trot.facing, ..Pen::new(p, camera.zoom) };
                    if !matches!(b.mood, Mood::Hides) {
                        shadow(p, 0.15 * camera.zoom);
                    }
                    let coat = world.beast_coat();
                    pen.trace(look.ink(), |pen| beast::draw(pen, b, coat, trot, self.time, look));
                }
                Thing::Bait(b) => {
                    let (look, pen) = (self.look(b.pos), Pen::new(p, camera.zoom));
                    pen.trace(look.ink(), |pen| rooter::bait(pen, b, look));
                }
                Thing::Heap(h) => {
                    let (look, pen) = (self.look(h.pos), Pen::new(p, camera.zoom));
                    pen.trace(look.ink(), |pen| rooter::heap(pen, h, world.mouldy(h), look));
                }
                Thing::Rut(r) => {
                    let pen = Pen::new(camera.to_screen(r.pos.to_plane()), camera.zoom);
                    rooter::rut(&pen, r, world.loose_rut(r), self.look(r.pos));
                }
                Thing::Tilth(hex, loose) => {
                    let pen = Pen::new(camera.to_screen(hex.to_plane()), camera.zoom);
                    rooter::tilth(&pen, loose, self.look(hex));
                }
                Thing::Fence(f, front) => {
                    let (look, pen) = (self.look(f.pos), Pen::new(camera.to_screen(f.pos.to_plane()), camera.zoom));
                    pen.trace(look.ink(), |pen| rooter::fence(pen, front, (world.frail(f), f.cane), look));
                }
                Thing::Lair(hex) => {
                    let pen = Pen::new(camera.to_screen(hex.to_plane()), camera.zoom);
                    rooter::lair(&pen, self.look(hex));
                }
                Thing::Rooter(r) => {
                    let Some(&trot) = self.rooters.get(&r.id) else { continue };
                    let look = self.look(Hex::from_plane(at.x, at.y));
                    let pen = Pen { flip: trot.facing, ..Pen::new(p, camera.zoom) };
                    shadow(p, 0.32 * camera.zoom);
                    let coat = world.rooter_coat();
                    pen.trace(look.ink(), |pen| rooter::draw(pen, r, coat, trot, self.time, look));
                }
                Thing::Bell(b) => {
                    let (look, pen) = (self.look(b.pos), Pen::new(p, camera.zoom));
                    // Отзвенев, ещё долго качается.
                    let ago = world.since_ring(b).unwrap_or(f32::MAX);
                    let swing = 0.05 * (self.time * 1.3 + b.pos.q as f32).sin()
                        + 0.75 * (-ago / 2.5).exp() * (self.time * 11.0).sin();
                    pen.trace(look.ink(), |pen| produce::bell_cord(pen, b.ore, swing, look));
                }
                Thing::Furniture(f) => self.draw_furniture(world, p, camera.zoom, f),
                Thing::Grave(hex, f) => self.draw_grave(p, camera.zoom, hex, f),
                Thing::Body(b) => self.draw_body(p, camera.zoom, b),
                Thing::Gift(o) => self.draw_offering(p, camera.zoom, o),
                Thing::Tablet(t) => self.draw_tablet(p, camera.zoom, t),
                Thing::Shade(s) => self.draw_shade(world, p, camera.zoom, s),
                Thing::Person(s) => self.draw_settler(world, p, camera.zoom, s, selected == Some(s.id)),
            }
        }
    }

    /// Фактура верхнего слоя: по ней сорт виден и там, где цвета почти не различить.
    fn draw_cover(&self, camera: &Camera, hex: Hex, tile: &Tile) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let (look, pen) = (self.look(hex), Pen::new(at, camera.zoom));
        match tile.top() {
            Some(c) if c.matter == Matter::Turf => {
                // Воспоминание неподвижно: ветер есть только на свету.
                let sway = (self.time * 1.3 + hex.q as f32 * 2.3 + hex.r as f32).sin() * 0.05 * look.warmth;
                soil::grass(&pen, hex, c, tile.growth as f32 / world::GROWTH_MAX as f32, sway, look);
            }
            Some(c) => soil::clay(&pen, hex, c, look),
            None => soil::floor(&pen, hex, look),
        }
    }

    /// Глубину видно и без цвета: на мелком сквозь воду лежат камешки, и чем глубже, тем их меньше,
    /// а на глубоком ходят гребни.
    fn draw_water(&self, camera: &Camera, hex: Hex, depth: u32, fires: &[Fire]) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let (look, pen) = (self.look(hex), Pen::new(at, camera.zoom));
        let roll = |salt: u64, k: u32| noise::hash01(salt, hex.q as i64, hex.r as i64, k as i64);
        let c = water(depth);
        let shade = |by: f32| look.paint(Color::new(c.r * by, c.g * by, c.b * by, 1.0));
        if depth == 0 {
            pen.oval(vec2(0.0, 0.02), vec2(0.62, 0.40), look.paint(Color::new(0.24, 0.20, 0.16, 1.0)));
            pen.oval(vec2(0.0, 0.0), vec2(0.57, 0.36), shade(1.0));
            pen.oval(vec2(-0.16, 0.10), vec2(0.18, 0.05), shade(1.25));
            return;
        }
        for k in 0..(4u32.saturating_sub(depth)) * 3 {
            let spot = Vec2::from_angle(std::f32::consts::TAU * roll(61, k)) * 0.72 * roll(62, k).sqrt();
            let size = 0.045 + 0.035 * roll(63, k);
            pen.oval(spot, vec2(size, size * 0.65), shade(0.80));
        }
        // Воспоминание неподвижно: волны ходят только на свету.
        let drift = 0.06 * (self.time * 0.9 + roll(64, 0) * 6.0).sin() * look.warmth;
        for k in 0..depth.saturating_sub(3) {
            let y = 0.42 - 0.42 * k as f32;
            let x = 0.5 * (roll(65, k) - 0.5) + drift;
            pen.limb(vec2(x - 0.24, y), vec2(x, y + 0.06), 0.03, shade(1.45));
            pen.limb(vec2(x, y + 0.06), vec2(x + 0.24, y), 0.03, shade(1.45));
        }
        // Огонь дробится в воде: чем он ближе, тем бликов больше, и дрожат они вместе с ним.
        for fire in fires {
            let near = (1.0 - fire.far(at, camera.zoom)).max(0.0);
            for k in 0..(near * near * 9.0) as u32 {
                let x = 1.1 * (roll(66, k) - 0.5) + 0.05 * (self.time * 1.7 + k as f32 * 2.1).sin();
                let y = 1.0 * (roll(67, k) - 0.5);
                let blink = (self.time * (1.3 + roll(68, k)) + 6.0 * roll(69, k)).sin().max(0.0);
                let wide = (0.05 + 0.10 * near) * fire.sway;
                pen.limb(vec2(x - wide, y), vec2(x + wide, y), 0.028, FLAME.with_alpha(0.75 * near * blink));
            }
        }
    }

    /// Стоячая вода мутнеет и зацветает: по ряске её и узнают.
    fn draw_scum(&self, camera: &Camera, hex: Hex, depth: u32) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let (look, pen) = (self.look(hex), Pen::new(at, camera.zoom));
        let roll = |salt: u64, k: u32| noise::hash01(salt, hex.q as i64, hex.r as i64, k as i64);
        let size = if depth == 0 { vec2(0.42, 0.25) } else { Vec2::splat(0.80) };
        let murk = look.paint(Color::new(0.40, 0.47, 0.26, 1.0)).with_alpha(0.35);
        if depth == 0 {
            pen.oval(vec2(0.0, 0.0), size * 1.05, murk);
        } else {
            pen.shape(&std::array::from_fn::<Vec2, 6, _>(|k| edge(k).0), murk);
        }
        for k in 0..if depth == 0 { 9 } else { 22 } {
            let spot = Vec2::from_angle(std::f32::consts::TAU * roll(161, k)) * roll(162, k).sqrt() * size;
            let r = 0.028 + 0.030 * roll(163, k);
            let by = 0.85 + 0.3 * roll(164, k);
            pen.oval(spot, vec2(r, 0.7 * r), look.paint(Color::new(0.46 * by, 0.60 * by, 0.26 * by, 1.0)));
        }
    }

    /// Берег озера неровный, с мокрой кромкой. Ров узнают как раз по тому, что у него край ровный.
    fn draw_shore(&self, world: &World, camera: &Camera, hex: Hex) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let (look, pen) = (self.look(hex), Pen::new(at, camera.zoom));
        let dry = |h: &Hex| world.tile(*h).is_some_and(|t| t.terrain != Terrain::Water);
        let c = water(world.depth(hex).unwrap_or(0));
        let foam = look.paint(Color::new(c.r * 1.25 + 0.05, c.g * 1.22 + 0.05, c.b * 1.12 + 0.04, 1.0));
        for (k, _) in hex.neighbors().iter().enumerate().filter(|(k, n)| dry(n) && known(world, hex, *k)) {
            let (a, b) = edge(k);
            let out = ((a + b) / 2.0).normalize();
            const JOINTS: usize = 6;
            let lap = 0.015 * (self.time * 1.1 + k as f32 + hex.q as f32).sin() * look.warmth;
            let joint = |j: usize, deep: f32| {
                let wave = noise::hash01(150 + j as u64, hex.q as i64, hex.r as i64, k as i64);
                // У концов стороны кромка сходится с соседней.
                let ends = if j == 0 || j == JOINTS { 0.0 } else { 0.07 * wave + lap };
                a.lerp(b, j as f32 / JOINTS as f32) - out * (deep + ends)
            };
            for j in 0..JOINTS {
                let rim = |j: usize| a.lerp(b, j as f32 / JOINTS as f32);
                pen.shape(&[rim(j), rim(j + 1), joint(j + 1, 0.035), joint(j, 0.035)], foam);
            }
        }
    }

    /// Дёрн нависает над глиной и плитой: край у него рваный.
    fn draw_fringe(&self, world: &World, camera: &Camera, hex: Hex, tile: &Tile) {
        let Some(turf) = tile.top().filter(|c| c.matter == Matter::Turf) else { return };
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) || tile.terrain == Terrain::Water || camera.zoom < FINE * 0.6 {
            return;
        }
        let pen = Pen::new(at, camera.zoom);
        for (k, n) in hex.neighbors().iter().enumerate() {
            let bare = |t: &Tile| t.terrain != Terrain::Water && t.top().is_none_or(|c| c.matter != Matter::Turf);
            if world.tile(*n).is_some_and(bare) && known(world, hex, k) {
                // Край лежит на границе, и света на нём поровну от обоих гексов.
                let (here, there) = (self.look(hex), self.look(*n));
                let look = Look {
                    brightness: (here.brightness + there.brightness) / 2.0,
                    warmth: (here.warmth + there.warmth) / 2.0,
                    ..here
                };
                soil::fringe(&pen, hex, k, edge(k), turf, look);
            }
        }
    }

    /// Выкопанное отличается от озера ровными берегами: вдоль каждой стороны, где кончается вода,
    /// тянется срезанный лопатой край.
    fn draw_banks(&self, world: &World, camera: &Camera, hex: Hex) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let (look, pen) = (self.look(hex), Pen::new(at, camera.zoom));
        let water = |h: &Hex| world.tile(*h).is_some_and(|t| t.terrain == Terrain::Water);
        for (k, n) in hex.neighbors().iter().enumerate() {
            if water(n) {
                continue;
            }
            let (a, b) = edge(k);
            let inner = 1.0 - BANK / APOTHEM;
            pen.shape(&[a, b, b * inner, a * inner], look.paint(CUT));
            pen.limb(a * inner, b * inner, 0.025, look.paint(darker(CUT, 0.55)));
        }
    }

    /// Мост — настил от одной стороны гекса до противоположной: доски поперёк
    /// или стволы бамбука вдоль, перехваченные верёвкой.
    fn draw_bridge(&self, camera: &Camera, hex: Hex, bridge: Bridge) {
        let at = camera.to_screen(hex.to_plane());
        if !camera.sees(at) {
            return;
        }
        let look = self.look(hex);
        Pen::new(at, camera.zoom).trace(look.ink(), |pen| self.lay_bridge(pen, hex, bridge, look));
    }

    fn lay_bridge(&self, pen: &Pen, hex: Hex, bridge: Bridge, look: Look) {
        let axis = bridge.axis;
        // `a`, `b` — сторона у ближнего к костру берега: там у подъёмного моста петли.
        let inner = |k: usize| hex.neighbors()[k % 6].distance(Hex::ORIGIN);
        let near = if inner(axis as usize + 3) < inner(axis as usize) { axis as usize + 3 } else { axis as usize };
        let (a, b) = edge(near);
        let (c, d) = edge(near + 3);
        // Края настила чуть внутри углов гекса, чтобы было видно воду по бокам.
        let (a, b, c, d) = (a.lerp(b, 0.08), b.lerp(a, 0.08), c.lerp(d, 0.08), d.lerp(c, 0.08));
        let Some(up) = bridge.lift else {
            self.lay_deck(pen, [a, b, c, d], bridge.deck, look);
            return;
        };
        // Поднятый стоит у петель, чуть откинувшись к воде, и под ним снова вода.
        let rise = vec2(0.0, LIFT_HEIGHT) + (d - a) * LIFT_LEAN;
        let far = if up { [b + rise, a + rise] } else { [c, d] };
        let posts = [a, b].map(|p| p + (a - d).normalize() * 0.14);
        for p in posts {
            pen.limb(p, p + vec2(0.0, 0.62), 0.07, look.paint(darker(PLANK, 0.5)));
        }
        if up {
            self.lay_deck(pen, [a, b, far[0], far[1]], bridge.deck, look);
        } else {
            self.lay_deck(pen, [a, b, c, d], bridge.deck, look);
        }
        // Верёвки от столбов к дальнему краю настила.
        pen.limb(posts[0] + vec2(0.0, 0.60), far[1], 0.022, look.paint(ROPE));
        pen.limb(posts[1] + vec2(0.0, 0.60), far[0], 0.022, look.paint(ROPE));
    }

    /// Настил прямоугольником `a b c d`: `a b` и `c d` — его концы.
    fn lay_deck(&self, pen: &Pen, [a, b, c, d]: [Vec2; 4], deck: Deck, look: Look) {
        let shade = vec2(0.0, -0.07);
        pen.shape(&[a + shade, b + shade, c + shade, d + shade], look.paint(Color::new(0.0, 0.0, 0.0, 0.35)));
        if deck == Deck::Plank {
            pen.shape(&[a, b, c, d], look.paint(PLANK));
            // Доски поперёк, брусья вдоль.
            for k in 1..PLANKS {
                let t = k as f32 / PLANKS as f32;
                pen.limb(a.lerp(d, t), b.lerp(c, t), 0.02, look.paint(darker(PLANK, 0.7)));
            }
            pen.limb(a, d, 0.05, look.paint(darker(PLANK, 0.6)));
            pen.limb(b, c, 0.05, look.paint(darker(PLANK, 0.6)));
            return;
        }
        // Стволы вдоль, от берега до берега: тот же бамбук, что лежит в запасе.
        let canes = Deck::Cane.cost().1;
        let wide = a.distance(b) / canes as f32;
        for k in 0..canes {
            let t = (k as f32 + 0.5) / canes as f32;
            produce::cane(pen, a.lerp(b, t), d.lerp(c, t), wide * 0.95, 1.0, look);
        }
        // Верёвка перехватывает стволы у обоих берегов.
        for t in [0.12, 0.88] {
            pen.limb(a.lerp(d, t), b.lerp(c, t), 0.035, look.paint(ROPE));
        }
    }

    fn draw_plant(&self, p: Vec2, z: f32, hex: Hex, tile: &Tile, light: Vec2) {
        let look = self.look(hex);
        let roll = |salt| noise::hash01(salt, hex.q as i64, hex.r as i64, 0);
        let p = p + vec2(roll(1) - 0.5, roll(2) - 0.5) * z * 0.3;
        // Воспоминание неподвижно: ветер есть только на свету.
        let sway = (self.time * 1.3 + roll(3) * 6.0).sin() * 0.05 * z * look.warmth;
        match tile.terrain {
            _ if tile.young => {
                let growth = tile.growth as f32 / world::GROWTH_MAX as f32;
                let pen = Pen::new(p, z);
                if let Some(crop) = tile.crop {
                    produce::sprout(&pen, Vec2::ZERO, growth, sway / z, (crop.place, crop.kind.hue), look);
                }
            }
            Terrain::Tree => {
                let size = z * (1.35 + 0.5 * roll(4));
                // Дерево, заслонившее человека, просвечивает.
                let hides = self.bodies.values().any(|b| {
                    let body = self.camera.to_screen(b.at);
                    (body.x - p.x).abs() < z && (0.0..z * 2.6).contains(&(p.y - body.y))
                });
                let alpha = if hides { 0.35 } else { 1.0 };
                blot(p, vec2(0.30, 0.15) * size, BLACK.with_alpha(0.45 * alpha));
                let stand = Stand { at: p, size, sway: sway / z * 0.8, light, alpha };
                tree::draw(stand, tile, roll, look);
            }
            Terrain::Bamboo => {
                let growth = tile.growth as f32 / world::GROWTH_MAX as f32;
                let pen = Pen::new(self.camera.to_screen(hex.to_plane()), z);
                // Как и дерево, заросль перед человеком просвечивает.
                let hides = self.bodies.values().any(|b| {
                    let body = self.camera.to_screen(b.at);
                    (body.x - pen.at.x).abs() < z && (-0.2 * z..z * 2.0).contains(&(pen.at.y - body.y))
                });
                produce::thicket(&pen, growth, sway / z, roll, if hides { 0.4 } else { 1.0 }, look);
            }
            Terrain::Bush => {
                shadow(p, z * 0.45);
                tree::bush(Stand { at: p, size: z, sway: sway / z * 2.0, light, alpha: 1.0 }, look);
            }
            Terrain::Rock => {
                let center = p - vec2(0.0, z * 0.28);
                tree::rock(Stand { at: p, size: z, sway: 0.0, light, alpha: 1.0 }, roll, look);
                if let Some(lode) = tile.vein {
                    let pen = Pen::new(center, z);
                    produce::druse(&pen, vec2(0.0, -0.14), 0.26, lode.ore, lode.left, look);
                }
            }
            _ => {}
        }
        if let Some(herb) = tile.herb() {
            produce::herb(&Pen::new(p, z), vec2(0.0, -0.20), 0.62, herb, sway / z, look);
        }
        if !tile.heap.is_empty() {
            let pen = Pen::new(self.camera.to_screen(hex.to_plane()), z);
            pen.trace(look.ink(), |pen| soil::stack(pen, vec2(0.0, -0.10), 0.20, &tile.heap, look));
        }
        for k in 0..tile.logs {
            let pen = Pen::new(p, z);
            let (x, y) = [(-0.05, -0.16), (0.06, 0.04), (0.0, 0.20)][k as usize % 3];
            let ends = (vec2(x - 0.48, y - 0.05), vec2(x + 0.46, y + 0.05));
            pen.trace(look.ink(), |pen| produce::timber(pen, ends, 0.24, Cut::Log, produce::bark(tile.breed), look));
        }
        if tile.glows() {
            let pen = Pen::new(p, z);
            for (x, y, r) in [(-0.28, -0.13, 0.06), (-0.10, -0.20, 0.045), (0.12, -0.10, 0.07), (0.26, -0.17, 0.04)] {
                pen.dot(vec2(x, y), r, produce::COLD.with_alpha(0.9));
            }
        }
        if let Some(crop) = tile.harvest() {
            self.draw_crop(p, z, sway, crop, look);
        }
        if tile.pelts > 0 {
            let fur = look.paint(Color::new(0.30, 0.25, 0.42, 1.0));
            draw_ellipse(p.x, p.y, z * 0.26, z * 0.14, 0.0, fur);
            draw_ellipse(
                p.x - z * 0.05,
                p.y - z * 0.05,
                z * 0.16,
                z * 0.07,
                0.0,
                look.paint(Color::new(0.42, 0.36, 0.56, 1.0)),
            );
        }
    }

    /// Плоды там, где им положено расти.
    fn draw_crop(&self, p: Vec2, z: f32, sway: f32, crop: Crop, look: Look) {
        let pen = Pen::new(p, z);
        let sway = sway / z;
        let spots: &[(f32, f32)] = match crop.place {
            Grows::Under => return produce::flower(&pen, Vec2::ZERO, crop.kind.hue, sway, look),
            Grows::Bush => {
                &[(-0.25, 0.20), (0.22, 0.22), (0.0, 0.40), (-0.06, 0.12), (0.16, 0.46), (-0.20, 0.42), (0.34, 0.10)]
            }
            Grows::Tree => {
                &[(-0.32, 0.62), (0.30, 0.66), (0.0, 0.88), (-0.18, 1.12), (0.20, 1.16), (0.02, 0.56), (0.40, 0.92)]
            }
            Grows::Ground => {
                // Плеть, чтобы лежащее не казалось обронённым.
                let vine = look.paint(Color::new(0.26, 0.48, 0.20, 1.0));
                pen.limb(vec2(-0.42, 0.02), vec2(0.0, 0.10), 0.05, vine);
                pen.limb(vec2(0.0, 0.10), vec2(0.44, 0.0), 0.05, vine);
                &[(-0.26, 0.06), (0.24, 0.04), (0.0, 0.16), (-0.08, -0.08), (0.40, 0.14), (-0.44, 0.16), (0.14, -0.14)]
            }
        };
        let all = crop.fruits().flat_map(|(f, n)| (0..n).map(move |_| f));
        // Крупные — в глубине, мелкие поверх.
        let mut all: Vec<_> = all.collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.size as usize));
        for (f, &(x, y)) in all.into_iter().zip(spots) {
            let lift = if crop.place == Grows::Ground { 0.6 * produce::radius(f.size) } else { 0.0 };
            produce::fruit(&pen, vec2(x + sway * y, y + lift), produce::radius(f.size), f.kind, look);
        }
    }

    /// Камни вокруг костра и дрова в нём.
    fn lay_hearth(&self, pen: &Pen, side: &Side) {
        let blaze = side.blaze;
        let around = tlr_sim::soil::HEARTH;
        for k in 0..around {
            // Дальние первыми, чтобы ближние их закрывали.
            let step = k.div_ceil(2);
            let turn = if k % 2 == 0 { step as f32 } else { -(step as f32) };
            let a = (0.25 + turn / around as f32) * std::f32::consts::TAU;
            let at = vec2(a.cos() * 0.62, a.sin() * 0.44);
            // Камни по одному уступают место кирпичам, начиная с ближних.
            match side.hearth.get(around - 1 - k) {
                Some(&brick) => soil::cube(pen, at, 0.17, brick, self.look(side.pos)),
                None => pen.dot(at, 0.13, Color::new(0.42, 0.34, 0.30, 1.0)),
            }
        }
        // Чем больше огонь, тем больше под ним дров; без огня остаётся зола.
        pen.oval(vec2(0.0, 0.0), vec2(0.44, 0.26), Color::new(0.17, 0.15, 0.15, 1.0));
        let log = Color::new(0.30, 0.17, 0.09, 1.0);
        let char = Color::new(0.13, 0.10, 0.10, 1.0);
        let wood = if blaze <= Blaze::Embers { char } else { log };
        let logs = match blaze {
            Blaze::Out | Blaze::Embers => 2,
            Blaze::Low => 2,
            Blaze::Steady => 4,
            Blaze::High => 6,
        };
        for k in 0..logs {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let up = 0.07 * (k / 2) as f32;
            let long = if blaze <= Blaze::Embers { 0.26 } else { 0.40 };
            pen.limb(vec2(-long, (-0.11 * side) + up), vec2(long, (0.11 * side) + up), 0.14, wood);
        }
    }

    fn draw_fire(&self, p: Vec2, z: f32, level: f32, side: &Side) {
        let (blaze, sweltering) = (side.blaze, side.sweltering);
        let pen = Pen::new(p, z);
        pen.trace(figure::INK, |pen| self.lay_hearth(pen, side));
        if blaze == Blaze::Embers {
            // Головешки: пламени нет, угли то разгораются, то темнеют.
            for k in 0..9 {
                let own = |salt: i64| noise::hash01(733, k, salt, 0);
                let at = vec2((own(0) - 0.5) * 0.62, (own(1) - 0.5) * 0.30);
                let breath = 0.5 + 0.5 * (self.time * (1.2 + own(2)) + 6.0 * own(3)).sin();
                let glow = Color::new(0.55 + 0.45 * breath, 0.12 + 0.30 * breath, 0.05, 1.0);
                pen.oval(at, vec2(0.13, 0.10), glow.with_alpha(0.22));
                pen.dot(at, 0.05 + 0.02 * breath, glow);
            }
        }
        if blaze <= Blaze::Embers {
            // Дымок над золой.
            for k in 0..4 {
                let rise = (self.time * 0.22 + k as f32 / 4.0).fract();
                let at = vec2((self.time + 2.0 * k as f32).sin() * 0.10 * rise, 0.10 + 1.1 * rise);
                pen.dot(at, 0.05 + 0.09 * rise, Color::new(0.55, 0.53, 0.55, 0.28 * (1.0 - rise)));
            }
        } else {
            let size = z * match blaze {
                Blaze::Low => 0.40,
                Blaze::High => 1.35,
                _ => 0.72 + 0.20 * level.min(1.0),
            };
            self.flame(p, size, 0.0);
            if blaze == Blaze::High {
                // Перестарались: языки рвутся в стороны.
                for side in [-1.0, 1.0] {
                    self.flame(p + vec2(side * 0.34 * z, 0.06 * z), size * 0.55, side);
                }
            }
            if side.smoky {
                self.lay_smoke(&pen, self.look(side.pos));
            }
            if sweltering {
                // Горючая руда раскаляет костёр добела.
                for (k, c) in [(0.62, Color::new(1.0, 0.97, 0.86, 1.0)), (0.34, Color::new(0.62, 0.82, 1.0, 1.0))] {
                    let tip = vec2(p.x + (self.time * 11.0).sin() * size * 0.04, p.y - size * 1.5 * k);
                    let half = size * 0.42 * k;
                    draw_triangle(vec2(p.x - half, p.y), vec2(p.x + half, p.y), tip, c);
                    draw_ellipse(p.x, p.y, half, half * 0.6, 0.0, c);
                }
            }
        }
    }

    /// Дёрн на углях: сам не горит, а дым от него густой и стелется над двором.
    fn lay_smoke(&self, pen: &Pen, look: Look) {
        let sod = tlr_sim::Cube { matter: Matter::Turf, grade: 0 };
        for x in [-0.16, 0.15] {
            pen.trace(figure::INK, |pen| soil::cube(pen, vec2(x, -0.08), 0.10, sod, look));
        }
        for k in 0..10 {
            let rise = (self.time * 0.16 + k as f32 / 10.0).fract();
            let sway = (self.time * 0.7 + 2.0 * k as f32).sin() * 0.20;
            let at = vec2((sway + 0.5 * (k as f32 * 2.4).sin()) * rise, 0.30 + 1.5 * rise);
            pen.dot(at, 0.10 + 0.24 * rise, Color::new(0.86, 0.86, 0.84, 0.50 * (1.0 - rise)));
        }
    }

    /// Глина у костра: справа сохнет вылепленное, слева на камнях стоит готовый горшок.
    fn draw_crockery(&self, world: &World, p: Vec2, z: f32, side: &Side) {
        let look = self.look(side.pos);
        let pen = Pen::new(p, z);
        let [raw, fired] = side.grades;
        // Что обжигают в печи, того снаружи не видно.
        if let Some(dryness) = side.drying.filter(|_| !side.inside) {
            let at = if side.baking { vec2(0.0, -0.22) } else { vec2(0.72, -0.12) };
            pen.trace(look.ink(), |pen| produce::crock(pen, at, 0.24, produce::raw_clay(dryness, raw), look));
        }
        if side.shards {
            pen.trace(look.ink(), |pen| produce::shards(pen, vec2(0.42, -0.50), 0.13, look));
        }
        // Горшок, по которому стучат, на коленях у стучащего.
        let mut here = world.settlers().iter().filter(|s| s.hearth == side.pos);
        let taken = here.clone().any(|s| matches!(s.drumming(), Some((Surface::Pot, ..))));
        if let Some(wear) = side.crock.filter(|_| !taken) {
            pen.trace(look.ink(), |pen| {
                produce::old_crock(pen, vec2(-0.36, -0.34), 0.28, (wear, fired, side.glazed), side.pot, look);
                produce::pot_paint(pen, vec2(-0.36, -0.34), 0.28, side.painted[0], look);
            });
        }
        // Кора лежит на горшке, а пока в нём что-то готовят, стоит рядом.
        if side.lidded && side.crock.is_some() && !taken {
            let busy = side.pot.is_some() || side.water;
            pen.trace(look.ink(), |pen| {
                if busy {
                    produce::lid(pen, vec2(-0.66, -0.36), 0.17, true, look)
                } else {
                    produce::lid(pen, vec2(-0.36, 0.02), 0.24, false, look)
                }
            });
        }
        if let Some(ore) = side.spill {
            pen.trace(look.ink(), |pen| produce::puddle(pen, vec2(0.62, -0.62), 0.17, ore, look));
        }
        // Вода в горшке парит, а вскипевшая стоит рядом в туесках.
        if side.water {
            for k in 0..3 {
                let rise = (self.time * 0.6 + k as f32 / 3.0).fract();
                let at = vec2(-0.44 + 0.08 * k as f32, 0.0 + 0.45 * rise);
                pen.dot(at, 0.04 + 0.05 * rise, Color::new(0.90, 0.93, 0.95, 0.35 * (1.0 - rise)));
            }
        }
        for k in 0..side.boiled.div_ceil(2) {
            let at = vec2(-0.78 + 0.17 * k as f32, -0.62 - 0.07 * (k % 2) as f32);
            pen.trace(look.ink(), |pen| produce::pail(pen, at, 0.10, look));
        }
        // Второй горшок и барабан стоят поодаль от огня.
        let aside = vec2(0.10, -0.86);
        if let Some((grade, glazed)) = side.second {
            pen.trace(look.ink(), |pen| {
                produce::old_crock(pen, aside, 0.22, (0.0, grade, glazed), None, look);
                produce::pot_paint(pen, aside, 0.22, side.painted[1], look);
            });
        }
        let played = here.any(|s| matches!(s.drumming(), Some((Surface::Drum, ..))));
        if let Some(drum) = side.drum.filter(|_| !played) {
            pen.trace(look.ink(), |pen| produce::drum(pen, aside, 0.26, drum, look));
        }
    }

    /// Языки пламени. `size` — высота в пикселях.
    fn flame(&self, p: Vec2, size: f32, salt: f32) {
        self.blown(p, size, salt, 0.0);
    }

    /// Пламя на ветру: `wind` от -1 до 1 — куда и насколько его сносит.
    fn blown(&self, p: Vec2, size: f32, salt: f32, wind: f32) {
        let layers = [(1.0, EMBER), (0.68, FLAME), (0.36, Color::new(1.0, 0.95, 0.75, 1.0))];
        for (scale, color) in layers {
            for tongue in [-1.0, 1.0, 0.0] {
                let wave = (self.time * 8.0 + salt * 5.0 + tongue * 2.1 + scale * 3.0).sin();
                let height = size * scale * (if tongue == 0.0 { 1.35 } else { 0.85 } + 0.16 * wave);
                let x = p.x + tongue * size * 0.24 * scale;
                let half = size * 0.30 * scale;
                // Перед приливом пламя ложится набок, будто прислушиваясь.
                let height = height * (1.0 - 0.55 * self.hush) * (1.0 - 0.55 * wind.abs());
                let swept = 0.75 * self.hush + (1.35 + 0.25 * wave) * wind;
                let tip = vec2(x + wave * size * 0.09 + size * scale * swept, p.y - height);
                draw_triangle(vec2(x - half, p.y), vec2(x + half, p.y), tip, color);
                draw_ellipse(x, p.y, half, half * 0.6, 0.0, color);
            }
        }
    }

    /// Лампа стоит на колышке, а факел — просто палка, воткнутая в землю, и видно, сколько её осталось.
    fn draw_lamp(&self, p: Vec2, z: f32, lamp: &Lamp, i: usize) {
        let look = self.look(lamp.pos);
        let pen = Pen::new(p, z);
        let wood = look.paint(Color::new(0.46, 0.30, 0.17, 1.0));
        shadow(p, z * 0.20);
        if !lamp.oil {
            let top = vec2(0.03, 0.30 + 0.55 * (lamp.fuel / lamp.capacity()).clamp(0.0, 1.0));
            pen.trace(look.ink(), |pen| pen.limb(vec2(0.0, -0.02), top, 0.07, wood));
            self.flame(pen.to_screen(top), z * 0.26, i as f32);
            return;
        }
        let (at, r) = (vec2(0.0, 0.80), 0.22);
        pen.trace(look.ink(), |pen| {
            pen.limb(vec2(0.0, -0.02), vec2(0.0, 0.62), 0.10, wood);
            for side in [-1.0, 1.0] {
                pen.limb(vec2(0.0, 0.42), vec2(side * 0.18, 0.66), 0.06, wood);
            }
            produce::lamp(pen, at, r, look);
        });
        if lamp.fuel > 0.0 {
            self.flame(pen.to_screen(at + produce::wick() * r), z * 0.20, i as f32);
        }
    }

    fn draw_kiln(&self, coaled: bool, p: Vec2, z: f32, kiln: &Kiln) {
        let pen = Pen::new(p, z);
        shadow(p, z * 0.75);
        let beat = 0.5 + 0.5 * (self.time * 7.0).sin();
        let glow = kiln.lit().then(|| match coaled {
            true => Color::new(1.0, 0.84 + 0.12 * beat, 0.50, 1.0),
            false => Color::new(1.0, 0.42 + 0.14 * beat, 0.10, 1.0),
        });
        let look = self.look(kiln.pos);
        pen.trace(look.ink(), |pen| produce::kiln(pen, &kiln.bricks, kiln.done, glow, look));
        if kiln.done && kiln.lit() {
            // Огонь гудит внутри, наружу вырываются лишь язычок да дым.
            self.flame(pen.to_screen(vec2(0.0, 0.92)), z * 0.14, 3.0);
            for k in 0..4 {
                let rise = (self.time * 0.25 + k as f32 / 4.0).fract();
                let at = vec2((self.time + 2.0 * k as f32).sin() * 0.10 * rise, 1.05 + 1.1 * rise);
                pen.dot(at, 0.06 + 0.10 * rise, Color::new(0.55, 0.53, 0.55, 0.26 * (1.0 - rise)));
            }
        }
    }

    /// Куча дров под землёй. Пора ли раскапывать, видно по дыму, как и людям.
    fn draw_mound(&self, smoke: Smoke, p: Vec2, z: f32, mound: &Mound) {
        let look = self.look(mound.pos);
        let pen = Pen::new(p, z);
        shadow(p, z * 0.70);
        let mut breeds: Vec<_> = Breed::all().into_iter().filter(|b| mound.wood[b.index()] > 0).collect();
        breeds.sort_by_key(|b| std::cmp::Reverse(mound.wood[b.index()]));
        let breed = |k: usize| produce::bark(breeds[k % breeds.len().max(1)]);
        if smoke == Smoke::Bare && !breeds.is_empty() {
            // Дрова стоят шатром.
            pen.trace(look.ink(), |pen| {
                for (k, x) in [-0.46, 0.46, -0.24, 0.24, 0.0].into_iter().enumerate() {
                    let ends = (vec2(x, 0.0), vec2(x * 0.16, 0.66));
                    produce::timber(pen, ends, 0.15, mound.cut, breed(k), look);
                }
            });
            return;
        }
        let Some(&cube) = mound.cover.first() else { return };
        let earth = look.paint(soil::color(cube));
        let dome: Vec<Vec2> = {
            let arc = (0..=10).map(|i| std::f32::consts::PI * i as f32 / 10.0);
            arc.map(|a| vec2(a.cos() * 0.66, a.sin() * 0.70 - 0.04)).collect()
        };
        pen.trace(look.ink(), |pen| {
            pen.oval(vec2(0.0, -0.03), vec2(0.70, 0.24), figure::darker(earth, 0.62));
            pen.shape(&dome, figure::darker(earth, 0.78));
            pen.oval(vec2(-0.10, 0.30), vec2(0.44, 0.28), earth);
            for k in 0..9 {
                let own = |salt: i64| noise::hash01(743, k, salt, 0);
                let at = vec2((own(0) - 0.5) * 0.95, 0.05 + 0.40 * own(1));
                pen.oval(at, vec2(0.07, 0.04), figure::darker(earth, 0.66));
            }
            // Отдушина.
            pen.oval(vec2(0.0, 0.64), vec2(0.11, 0.05), look.paint(Color::new(0.10, 0.08, 0.08, 1.0)));
        });
        let (tone, puffs, thick) = match smoke {
            Smoke::White => (Color::new(0.94, 0.93, 0.90, 1.0), 8, 0.60),
            Smoke::Blue => (Color::new(0.34, 0.52, 0.95, 1.0), 5, 0.55),
            _ => return,
        };
        // По дыму судят издали, поэтому на краю света его цвет не теряется в синеве.
        let dim = look.pure().paint(tone);
        let tone = Color::new((dim.r + tone.r) / 2.0, (dim.g + tone.g) / 2.0, (dim.b + tone.b) / 2.0, 1.0);
        for k in 0..puffs {
            let rise = (self.time * 0.20 + k as f32 / puffs as f32).fract();
            let at = vec2((self.time * 0.8 + 2.0 * k as f32).sin() * 0.16 * rise, 0.66 + 1.4 * rise);
            let size = if smoke == Smoke::White { 0.09 + 0.20 * rise } else { 0.05 + 0.09 * rise };
            pen.dot(at, size, tone.with_alpha(thick * (1.0 - rise)));
        }
    }

    fn draw_furniture(&self, world: &World, p: Vec2, z: f32, f: &Furniture) {
        let look = self.look(f.pos);
        match f.piece {
            Piece::Bench => shadow(p, z * 0.42),
            Piece::Table => shadow(p, z * 0.85),
            // Охапка травы лежит прямо на земле.
            Piece::Bed if f.make == Make::Grass => {}
            Piece::Bed => shadow(p, z * 0.80),
        }
        Pen::new(p, z).trace(look.ink(), |pen| self.lay_furniture(world, pen, f, look));
    }

    fn lay_furniture(&self, world: &World, pen: &Pen, f: &Furniture, look: Look) {
        let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
        let (board, plank, leg) = (paint(0.60, 0.42, 0.25), paint(0.50, 0.34, 0.20), paint(0.33, 0.21, 0.13));
        let slab = |x: f32, bottom: f32, top: f32, c: Color| {
            let lean = x * 0.94;
            pen.shape(&[vec2(-x, bottom), vec2(x, bottom), vec2(lean, top), vec2(-lean, top)], c);
        };
        // Бамбук вяжут жердями: свежий зелен, старый желтеет и сереет.
        let cane = |a: Vec2, b: Vec2, r: f32| produce::cane(pen, a, b, r, f.state, look);
        let rods = |x: f32, rows: &[f32], r: f32| {
            for (k, &y) in rows.iter().enumerate() {
                let lean = 0.02 * (k % 2) as f32;
                cane(vec2(-x, y + lean), vec2(x - lean, y), r);
            }
            // Обвязка у ножек.
            let (low, high) = (rows[rows.len() - 1], rows[0]);
            for side in [-0.8, 0.8] {
                pen.limb(vec2(side * x, low - 0.03), vec2(side * x, high + 0.03), 0.035, paint(0.80, 0.70, 0.42));
            }
        };
        match f.piece {
            Piece::Bench if f.make == Make::Cane => {
                for x in [-0.30, 0.30] {
                    cane(vec2(x, 0.22), vec2(x * 1.08, 0.02), 0.06);
                }
                rods(0.40, &[0.36, 0.30, 0.24], 0.07);
                self.lay_pattern(pen, vec2(0.0, 0.31), (0.20, 0.050), f, board, look);
            }
            Piece::Table if f.make == Make::Cane => {
                for x in [-0.60, 0.60] {
                    cane(vec2(x * 0.9, 0.40), vec2(x * 0.9, 0.14), 0.07);
                    cane(vec2(x, 0.36), vec2(x * 1.04, -0.10), 0.08);
                }
                rods(0.78, &[0.72, 0.65, 0.58, 0.51, 0.44, 0.37], 0.08);
                self.lay_pattern(pen, vec2(0.0, 0.425), (0.34, 0.050), f, board, look);
                self.lay_table(world, *pen, look, f.pos);
            }
            Piece::Bed if f.make == Make::Grass => {
                // Охапка травы прямо на земле: свежая зелёная, потом солома, потом труха.
                let fresh = if f.done { f.state } else { 0.0 };
                let mix = |a: f32, b: f32| b + (a - b) * fresh;
                let straw = |k: f32| paint(mix(0.40, 0.62) * k, mix(0.58, 0.50) * k, mix(0.22, 0.27) * k);
                let puff = if f.done { 0.06 + 0.10 * fresh } else { 0.02 };
                pen.oval(vec2(0.0, 0.12), vec2(0.82, 0.27), straw(0.62));
                pen.oval(vec2(0.0, 0.12 + puff), vec2(0.76, 0.22), straw(0.90));
                for k in 0..22 {
                    let own = |salt| noise::hash01(salt, f.pos.q as i64, f.pos.r as i64, k);
                    let root = vec2(1.45 * own(401) - 0.72, 0.02 + 0.26 * own(402));
                    let tip = root + vec2(0.26 * own(403) - 0.13, puff + 0.10 * own(404));
                    pen.limb(root, tip, 0.028, straw(0.75 + 0.5 * own(405)));
                }
                self.lay_blanket(world, pen, f, look);
            }
            Piece::Bed if f.make == Make::Cane => {
                for x in [-0.72, 0.72] {
                    cane(vec2(x, 0.14), vec2(x * 1.02, -0.08), 0.07);
                }
                rods(0.78, &[0.34, 0.06], 0.08);
                slab(0.70, 0.09, 0.35, paint(0.66, 0.66, 0.34));
                cane(vec2(-0.77, 0.02), vec2(-0.75, 0.52), 0.08);
                cane(vec2(-0.75, 0.50), vec2(-0.72, 0.30), 0.06);
                self.lay_blanket(world, pen, f, look);
            }
            Piece::Bench => {
                for x in [-0.32, 0.32] {
                    pen.limb(vec2(x, 0.24), vec2(x * 1.08, 0.02), 0.07, leg);
                }
                slab(0.42, 0.20, 0.25, plank);
                slab(0.42, 0.25, 0.36, board);
                self.lay_pattern(pen, vec2(0.0, 0.305), (0.20, 0.042), f, board, look);
            }
            Piece::Table => {
                for x in [-0.60, 0.60] {
                    pen.limb(vec2(x * 0.9, 0.40), vec2(x * 0.9, 0.16), 0.08, darker(leg, 0.8));
                    pen.limb(vec2(x, 0.36), vec2(x * 1.04, -0.10), 0.10, leg);
                }
                slab(0.78, 0.30, 0.37, plank);
                slab(0.78, 0.37, 0.74, board);
                for y in [0.49, 0.61] {
                    pen.limb(vec2(-0.74, y), vec2(0.74, y), 0.012, plank);
                }
                self.lay_pattern(pen, vec2(0.0, 0.425), (0.34, 0.050), f, board, look);
                self.lay_table(world, *pen, look, f.pos);
            }
            Piece::Bed => {
                for x in [-0.74, 0.70] {
                    pen.limb(vec2(x, 0.14), vec2(x, -0.08), 0.08, leg);
                }
                slab(0.78, -0.02, 0.07, plank);
                slab(0.78, 0.07, 0.34, board);
                pen.limb(vec2(-0.77, 0.02), vec2(-0.75, 0.50), 0.08, leg);
                let straw = paint(0.78, 0.68, 0.36);
                slab(0.70, 0.09, 0.36, straw);
                for k in 0..7 {
                    let x = -0.66 + 0.22 * k as f32;
                    pen.limb(vec2(x, 0.10), vec2(x + 0.05, 0.03), 0.025, straw);
                }
                self.lay_blanket(world, pen, f, look);
            }
        }
    }

    /// Узор по ближнему краю: миски и руки его не закрывают.
    fn lay_pattern(&self, pen: &Pen, at: Vec2, size: (f32, f32), f: &Furniture, ground: Color, look: Look) {
        if let Some(p) = f.paint {
            let mut ground = ground;
            if f.make == Make::Cane {
                // Узлы под краской зачищены.
                ground = look.paint(Color::new(0.72, 0.74, 0.42, 1.0));
                let half = vec2(1.35 * size.0, 0.0);
                pen.limb(at - half, at + half, 2.6 * size.1, ground);
            }
            produce::pattern(pen, at, size, &p, ground, look);
        }
    }

    /// Подушка и одеяло хозяина: по цвету видно, чья постель.
    fn lay_blanket(&self, world: &World, pen: &Pen, f: &Furniture, look: Look) {
        if !f.done {
            return;
        }
        pen.oval(vec2(-0.50, 0.30), vec2(0.18, 0.11), look.paint(Color::new(0.86, 0.80, 0.66, 1.0)));
        if world.settlers().iter().any(|s| s.pos == f.pos && world.in_bed(s)) {
            return;
        }
        let cover = look.paint(f.owner.map_or(Color::new(0.5, 0.48, 0.45, 1.0), figure::blanket));
        let fold = [vec2(-0.22, 0.07), vec2(0.74, 0.07), vec2(0.70, 0.40), vec2(-0.20, 0.40)];
        pen.shape(&fold, cover);
        pen.limb(vec2(-0.21, 0.08), vec2(-0.20, 0.39), 0.06, darker(cover, 1.35));
    }

    /// Столбик с кровлей и именем. Огонёк под ней виден и тогда, когда вокруг всё забыто.
    /// Тело на земле, укрытое плащом; несомое — на руках у несущего, чуть сбоку.
    fn draw_body(&self, p: Vec2, z: f32, body: &tlr_sim::Body) {
        let look = self.look(body.pos);
        let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
        let lift = if body.bearer.is_some() { vec2(0.22, 0.45) } else { vec2(0.0, 0.0) };
        let pen = Pen::new(p, z);
        shadow(p, z * 0.34);
        pen.trace(look.ink(), |pen| {
            pen.oval(lift + vec2(0.0, 0.08), vec2(0.34, 0.10), paint(0.36, 0.30, 0.26));
            pen.oval(lift + vec2(0.02, 0.12), vec2(0.26, 0.06), paint(0.46, 0.39, 0.33));
            pen.dot(lift + vec2(-0.36, 0.11), 0.09, paint(0.78, 0.66, 0.56));
        });
    }

    fn draw_grave(&self, p: Vec2, z: f32, hex: Hex, fallen: &Fallen) {
        let under = self.look(hex);
        let look = Look { brightness: under.brightness.max(0.14), warmth: under.warmth.max(0.5), ..under };
        let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
        let (wood, lit, dark) = (paint(0.42, 0.32, 0.23), paint(0.56, 0.43, 0.30), paint(0.24, 0.18, 0.15));
        let pen = Pen::new(p, z);
        shadow(p, z * 0.42);
        pen.trace(look.ink(), |pen| {
            // Камни у подножия.
            for (x, y, r) in [(-0.27, 0.02, 0.10), (-0.10, -0.06, 0.12), (0.12, -0.05, 0.11), (0.28, 0.03, 0.09)] {
                pen.oval(vec2(x, y), vec2(r, r * 0.7), paint(0.36, 0.35, 0.38));
                pen.oval(vec2(x - 0.01, y + 0.02), vec2(r * 0.75, r * 0.45), paint(0.48, 0.47, 0.49));
            }
            // Столб в две плоскости: светлая и теневая.
            pen.shape(&[vec2(-0.11, 0.0), vec2(0.03, 0.0), vec2(0.03, 1.02), vec2(-0.11, 1.02)], lit);
            pen.shape(&[vec2(0.03, 0.0), vec2(0.12, 0.03), vec2(0.12, 1.02), vec2(0.03, 1.02)], wood);
            // Зарубки вместо букв: у каждого имени свой узор.
            for k in 0..5u64 {
                let tilt = noise::hash01(83, fallen.id as i64, k as i64, 0) * 0.10 - 0.05;
                let y = 0.28 + 0.085 * k as f32;
                pen.limb(vec2(-0.085, y - tilt), vec2(0.005, y + tilt), 0.022, dark);
            }
            if let Some(p) = fallen.paint {
                // Один знак самого ушедшего, под зарубками имени.
                produce::token(pen, vec2(-0.04, 0.165), 0.056, &p, fallen.id, lit, look);
            }
            pen.shape(&[vec2(-0.32, 0.92), vec2(-0.26, 0.86), vec2(0.0, 1.16), vec2(0.0, 1.27)], lit);
            pen.shape(&[vec2(0.32, 0.92), vec2(0.26, 0.86), vec2(0.0, 1.16), vec2(0.0, 1.27)], wood);
        });
        // Поминки зажигают огонёк.
        if fallen.mourned {
            let at = pen.to_screen(vec2(-0.04, 0.80));
            draw_circle(at.x, at.y, z * 0.20 * self.flicker(fallen.id as f32), FLAME.with_alpha(0.14));
            self.flame(at, z * 0.085, fallen.id as f32);
        }
    }

    /// Куски коры между столбами: каждый знак — свой кусок.
    fn draw_tablet(&self, p: Vec2, z: f32, tablet: &Tablet) {
        let under = self.look(tablet.pos);
        // Вырезанное тьма не забирает.
        let look = Look { brightness: under.brightness.max(0.14), warmth: under.warmth.max(0.5), ..under };
        let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
        let (post, dark, board) = (paint(0.42, 0.32, 0.23), paint(0.24, 0.18, 0.15), paint(0.84, 0.69, 0.48));
        let pen = Pen::new(p, z);
        shadow(p, z * 0.55);
        const ROW: f32 = 0.235;
        let top = 0.34 + ROW * (record::SIGNS / 2) as f32;
        pen.trace(look.ink(), |pen| {
            for x in [-0.60, 0.0, 0.60] {
                pen.limb(vec2(x, 0.0), vec2(x, top), 0.07, post);
                pen.limb(vec2(x + 0.02, 0.0), vec2(x + 0.02, top), 0.03, dark);
            }
            for (k, sign) in tablet.signs.iter().enumerate() {
                let at = vec2(if k % 2 == 0 { -0.30 } else { 0.30 }, top - ROW * ((k / 2) as f32 + 0.5));
                let frame = |w: f32, h: f32| [vec2(-w, -h), vec2(w, -h), vec2(w, h), vec2(-w, h)].map(|c| at + c);
                pen.shape(&frame(0.29, 0.108), dark);
                pen.shape(&frame(0.28, 0.098), board);
                produce::sign(pen, at, &sign.note, look);
            }
        });
    }

    /// Что стоит на столе: перед каждым — то, чем он занят.
    fn lay_table(&self, world: &World, pen: Pen, look: Look, table: Hex) {
        let paint = |r, g, b| look.paint(Color::new(r, g, b, 1.0));
        let pebble = paint(0.72, 0.72, 0.76);
        pen.oval(vec2(0.0, 0.57), vec2(0.13, 0.05), paint(0.40, 0.26, 0.16));
        // В миске то, что и вправду есть в запасе.
        if let Some((food, state, _)) =
            world.provisions().into_iter().find(|f| f.0.prep != Prep::Stewed && f.1 != State::Rotten)
        {
            for k in 0..3 {
                produce::aged(&pen, vec2(-0.07 + 0.07 * k as f32, 0.61), 0.045, food.kind, Age::of(state), look);
            }
        }
        for s in world.settlers().iter().filter(|s| s.pos.distance(table) == 1 && world.sitting(s)) {
            let side = Vec2::from(s.pos.to_plane()) - Vec2::from(table.to_plane());
            let spot = vec2(side.x * 0.34, 0.56 - side.y * 0.08);
            let Some(action) = s.plan.front().filter(|_| s.work > 0) else {
                continue;
            };
            match action.verb() {
                "есть" => {
                    if let Action::Eat(item) = action
                        && let Some(food) = item.food()
                    {
                        produce::bowl(&pen, spot, 0.11, food.kind, look);
                    }
                }
                "строить" => {
                    for k in 0..(s.work / 14).min(7) {
                        let k = k as f32;
                        pen.oval(
                            spot + vec2(0.0, 0.055 * k),
                            vec2(0.07 - 0.006 * k, 0.034),
                            darker(pebble, 0.8 + 0.04 * k),
                        );
                    }
                }
                "чертить" => {
                    let sheet = [vec2(-0.16, -0.06), vec2(0.16, -0.06), vec2(0.14, 0.07), vec2(-0.14, 0.07)];
                    pen.shape(&sheet.map(|p| spot + p), paint(0.90, 0.84, 0.68));
                    pen.limb(spot + vec2(-0.09, -0.02), spot + vec2(0.0, 0.03), 0.014, paint(0.3, 0.2, 0.2));
                    pen.limb(spot + vec2(0.0, 0.03), spot + vec2(0.08, -0.01), 0.014, paint(0.3, 0.2, 0.2));
                }
                "играть в камешки с" => {
                    for (x, y) in [(-0.08, 0.0), (0.0, 0.03), (0.07, -0.02), (0.02, -0.04)] {
                        pen.dot(spot + vec2(x, y), 0.028, pebble);
                    }
                }
                _ => {}
            }
        }
    }

    fn draw_settler(&self, world: &World, p: Vec2, z: f32, s: &Settler, selected: bool) {
        let under = self.look(s.pos);
        // Тьма стирает человека понемногу: краски, тень, тело, глаза.
        let melt = Melt::of(s);
        let lit = under.brightness.clamp(0.42, 0.96);
        let look = Look { brightness: lit * (1.0 - 0.45 * melt.gone), warmth: melt.color, ..under };
        let body = self.bodies.get(&s.id);
        let still = Motion { facing: 1.0, stride: 0.0, pace: 0.0, run: 0.0, haul: 0.0, rest: Rest::Nowhere };
        let mut motion = body.map_or(still, |b| b.motion);
        // В воде стоят по щиколотку, а где глубже, там и по колено.
        let deep = wading(world, Hex::from_plane(self.body(s).x, self.body(s).y)).min(4);
        let sink = 0.09 * deep as f32;
        if matches!(motion.rest, Rest::Nowhere | Rest::Ground) && deep == 0 {
            // Под ногами темно и без огня, но длинную тень кладёт только он.
            fading_shadow(p, z * 0.26, 0.7 * melt.shadow);
        }
        if selected {
            draw_ellipse_lines(p.x, p.y, z * 0.50, z * 0.24, 0.0, 2.5, FLAME);
        }
        // Собеседники смотрят друг на друга, работающие — на дело, а схваченному не до того.
        if let Some(x) = self.gaze(world, s)
            && motion.pace < 0.3
            && motion.haul < 0.3
        {
            motion.facing = if x < p.x { -1.0 } else { 1.0 };
        }
        let mut pen = Pen { flip: motion.facing, ..Pen::new(p + vec2(0.0, sink * z), z) };
        if motion.rest == Rest::Bed {
            // Изголовье всегда слева, а лежат выше земли.
            pen = Pen { at: p - vec2(0.0, 0.16 * z), flip: 1.0, ..pen };
        }
        if motion.haul > 0.3 && deep == 0 {
            // Из-под пяток летят комья.
            for k in 0..5 {
                let own = |salt: i64| noise::hash01(s.face, k, salt, 13);
                let age = (self.time * (1.5 + own(0)) + own(1)).fract();
                let from = vec2(0.36 + 0.10 * own(2), 0.02);
                let at = from + vec2((0.12 + 0.28 * own(3)) * age, (0.9 * age * (1.0 - age)) * (0.5 + own(2)));
                pen.dot(at, 0.030 * (1.0 - 0.5 * age), look.paint(figure::darker(CUT, 0.75)));
            }
        }
        let pen = Pen { turn: pen.turn + figure::swaying(s), ..pen };
        let pen = figure::poise(pen, motion, figure::clock(s, self.time));
        let torch = pen.to_screen(figure::flame_at(s.lamp.is_some(), figure::sunk(s, motion), motion));
        // На бегу пламя стелется назад, и искры с него улетают за спину.
        let back = -motion.facing * motion.run;
        if s.torch > 0 && !s.asleep() {
            for k in 0..(6.0 * motion.run) as usize {
                let own = |salt: i64| noise::hash01(s.face, k as i64, salt, 11);
                let age = (self.time * (1.3 + 0.7 * own(0)) + own(1)).fract();
                let drift = vec2(back * (0.25 + 1.25 * age), -0.10 - 0.35 * age * own(2) + 0.12 * own(3));
                let spark = torch + drift * z;
                draw_circle(spark.x, spark.y, 0.030 * z * (1.0 - age), FLAME.with_alpha(1.0 - age));
            }
        }
        self.tear.begin(&pen, figure::head(s, motion), melt.torn, noise::hash01(s.face, 0, 0, 5));
        let head = figure::draw(pen, s, look, motion, self.time);
        self.tear.end();
        if melt.torn > 0.0 {
            // Глаза не тускнеют вместе с лицом: в черноте видны только они.
            let look = Look { brightness: 0.9, ..look };
            let shown = melt.eyes * (4.0 * melt.torn).min(1.0);
            figure::draw_eyes(head, s, look, shown, figure::clock(s, self.time));
        }
        if deep > 0 {
            self.lap(p, z, deep, sink, 0.30, under);
        }
        let side = self.sides.iter().find(|y| y.pos == s.hearth);
        if let (Some((Surface::Drum, ..)), Some(drum)) = (s.drumming(), side.and_then(|y| y.drum)) {
            pen.trace(look.ink(), |pen| produce::drum(pen, vec2(0.30, 0.08), 0.24, drum, look));
        }
        if let (Some((Surface::Pot, ..)), Some((side, wear))) = (s.drumming(), side.and_then(|y| Some((y, y.crock?)))) {
            let ware = (wear, side.grades[1], side.glazed);
            pen.trace(look.ink(), |pen| {
                produce::old_crock(pen, vec2(0.30, 0.10), 0.21, ware, None, look);
                produce::pot_paint(pen, vec2(0.30, 0.10), 0.21, side.painted[0], look);
            });
        }
        // Клочья уплывают от рук и плеч, и чем дальше, тем их больше.
        let flakes = (melt.torn * melt.eyes * 26.0) as usize;
        for k in 0..flakes {
            let own = |salt: i64| noise::hash01(s.face, k as i64, salt, 3);
            let rise = (self.time * (0.35 + 0.3 * own(0)) + own(1)).fract();
            let from = vec2((own(2) - 0.5) * 0.7, 0.35 + own(3) * 1.10);
            let at = from + vec2((self.time * 1.3 + k as f32).sin() * 0.06 + from.x * rise, rise * 0.55);
            pen.dot(at, 0.055 * (1.0 - rise), Color::new(0.62, 0.58, 0.78, 0.85 * (1.0 - rise)));
        }
        if s.torch > 0 && !s.asleep() {
            let size = if s.lamp.is_some() { 0.14 } else { 0.24 };
            self.blown(torch, z * size, s.id as f32, back);
        }
        if s.asleep() {
            for k in 0..3 {
                let rise = (self.time * 0.35 + k as f32 / 3.0).fract();
                let at = vec2(-0.35 + rise * 0.25, 0.60 + rise * 0.7);
                let half = 0.05 + 0.04 * rise;
                let corners = [vec2(-half, half), vec2(half, half), vec2(-half, -half), vec2(half, -half)];
                // Буква не должна отражаться вместе со спящим.
                let pen = Pen { at: pen.to_screen(at), flip: 1.0, ..pen };
                for ends in corners.windows(2) {
                    pen.limb(ends[0], ends[1], 0.022, WHITE.with_alpha(0.8 * (1.0 - rise)));
                }
            }
        }
    }

    /// Куда человеку смотреть: x на экране.
    fn gaze(&self, world: &World, s: &Settler) -> Option<f32> {
        // Поют и рассказывают лицом к огню: там и все остальные.
        let to_fire = match s.plan.front() {
            Some(Action::Recall(_)) => s.work > 0,
            Some(Action::Tale(id)) => *id == s.id && s.work > 0,
            _ => false,
        };
        if to_fire {
            return Some(self.camera.to_screen(s.hearth.to_plane()).x);
        }
        let other = match s.plan.front() {
            Some(
                Action::Talk(_, id)
                | Action::Rouse(id)
                | Action::Tale(id)
                | Action::Consult(id)
                | Action::Complain(id)
                | Action::Show(id, ..)
                | Action::Confront(id)
                | Action::Apologize(id)
                | Action::Persuade(id, _)
                | Action::Comfort(id)
                | Action::Nurse(id, _)
                | Action::Cure(id, ..)
                | Action::Give(id)
                | Action::Bestow(id),
            ) if s.work > 0 => Some(*id),
            _ => s.listening.map(|l| l.0),
        };
        let camera = &self.camera;
        if let Some(Action::Coax(id) | Action::Shoo(id)) = s.plan.front()
            && let Some(b) = world.beasts().iter().find(|b| b.id == *id && !b.hidden())
        {
            return Some(camera.to_screen(self.beast(b)).x);
        }
        if let Some(Action::Scratch(id)) = s.plan.front()
            && let Some(r) = world.rooters().iter().find(|r| r.id == *id)
        {
            return Some(camera.to_screen(self.rooter(r)).x);
        }
        if let Some(o) = other.and_then(|id| world.person(id)) {
            return Some(camera.to_screen(self.body(o)).x);
        }
        if world.sitting(s) {
            return world.table_by(s.pos).map(|t| camera.to_screen(t.to_plane()).x);
        }
        match *s.plan.front()? {
            Action::Extract(_, _, h)
            | Action::Pick(_, h)
            | Action::Drink(h)
            | Action::Scoop(_, h)
            | Action::Wash(Some(h))
            | Action::Cull(_, h)
            | Action::Sink(h)
            | Action::Hoard(_, _, h)
            | Action::Line(h)
            | Action::Paint(tlr_sim::Canvas::Seat(h) | tlr_sim::Canvas::Post(h))
            | Action::Unhoard(h)
            | Action::Rig(h)
            | Action::Dedicate(h)
            | Action::Draw(_, _, h)
            | Action::Craft(_, h)
            | Action::Lay(_, _, h)
            | Action::Sow(_, h)
            | Action::Till(h)
            | Action::Fence(h, _)
            | Action::Bait(h)
            | Action::Stuff(h) => Some(camera.to_screen(h.to_plane()).x),
            Action::Linger => Some(camera.to_screen(s.hearth.to_plane()).x),
            Action::Eat(_)
            | Action::Quaff(_)
            | Action::Sew(_)
            | Action::Twist
            | Action::Ply
            | Action::Bend
            | Action::Bind
            | Action::Whittle
            | Action::Haft
                if s.pos.distance(s.hearth) <= 2 =>
            {
                Some(camera.to_screen(s.hearth.to_plane()).x)
            }
            Action::Carve(_, h) | Action::Inscribe(h) | Action::Read(h) => Some(camera.to_screen(h.to_plane()).x),
            Action::Remember(id) => {
                let grave = world.fallen().iter().find(|f| f.id == id)?.grave?;
                Some(camera.to_screen(grave.to_plane()).x)
            }
            Action::Strike(id) | Action::Seize(id) | Action::Haul(id) => {
                let shade = world.shades().iter().find(|x| x.id == id)?;
                Some(camera.to_screen(shade.pos.to_plane()).x)
            }
            // Дозорный стоит спиной к огню.
            Action::Peer | Action::Knock => {
                let at = self.body(s);
                Some(camera.to_screen(at + vec2(at.x.signum(), 0.0)).x)
            }
            Action::Cook
            | Action::Boil
            | Action::Ladle
            | Action::Wash(None)
            | Action::Bake(_)
            | Action::WarmUp
            | Action::Plead(_)
            | Action::Pastime(_) => Some(camera.to_screen(Vec2::ZERO).x),
            _ => None,
        }
    }

    /// Тень — клок тьмы с глазами. Вдали от света видны одни глаза.
    /// Вода скрывает то, что в неё погружено, а вокруг расходится круг.
    fn lap(&self, p: Vec2, z: f32, depth: u32, sink: f32, wide: f32, look: Look) {
        let c = water(depth);
        let paint = |by: f32| look.paint(Color::new(c.r * by, c.g * by, c.b * by, 1.0));
        let ring = wide + 0.02 + 0.03 * (self.time * 3.0).sin();
        let top = Pen::new(p, z);
        top.oval(vec2(0.0, -0.5 * sink), vec2(wide, 0.5 * sink + 0.06), paint(1.0));
        draw_ellipse_lines(p.x, p.y, z * ring, z * ring * 0.36, 0.0, 1.5, paint(1.5));
    }

    /// След тени, скользящей над водой: тёмное отражение и круги, что расходятся от лохмотьев.
    fn glide(&self, p: Vec2, z: f32, depth: u32, wide: f32, look: Look, t: f32) {
        let c = water(depth);
        let paint = |by: f32| look.paint(Color::new(c.r * by, c.g * by, c.b * by, 1.0));
        let top = Pen::new(p, z);
        top.oval(vec2(0.0, 0.0), vec2(0.42 * wide, 0.15 * wide), paint(0.55));
        for k in 0..2 {
            let grown = (t * 0.5 + 0.5 * k as f32).fract();
            let ring = z * wide * (0.35 + 0.35 * grown);
            draw_ellipse_lines(p.x, p.y, ring, ring * 0.36, 0.0, 1.5, paint(1.5).with_alpha(1.0 - grown));
        }
    }

    fn draw_shade(&self, world: &World, p: Vec2, z: f32, shade: &Shade) {
        let t = self.time + shade.id as f32 * 3.1;
        let rage = if shade.held.is_some() { 0.8 } else { shade.nerve / 100.0 };
        let near = self.look(shade.pos).brightness.min(1.0);
        // Свет стирает тень, как тьма человека: она бледнеет, худеет и расползается клочьями.
        let gone = (shade.melt / MELT_MAX).clamp(0.0, 1.0);
        let pale = |dark: f32, lit: f32| (dark + lit * near) * (1.0 - gone) + (0.42 + 0.14 * near) * gone;
        let body = Color::new(pale(0.07, 0.10), pale(0.05, 0.05), pale(0.12, 0.13) + 0.06 * gone, 1.0);
        // Рост говорит о силе, а сложение — о том, чего от неё ждать.
        let size = z * (0.55 + 0.50 * shade.might) * (1.0 + 0.20 * rage) * (1.0 - 0.30 * gone);
        let snuffer = shade.ilk == Ilk::Snuffer;
        let (wide, tall) = if snuffer { (1.35, 0.72) } else { (0.78, 1.30) };
        let jerk = if shade.held.is_some() || shade.stun > 0 { (t * 31.0).sin() * 0.05 } else { 0.0 };
        // Где тени идут вброд, они погружаются, как люди, а где им нипочём и глубина, скользят над водой.
        let at = self.shade(shade);
        let depth = wading(world, Hex::from_plane(at.x, at.y));
        let glides = depth > 0 && world.moat() == Moat::Floats;
        let sink = if glides { 0.0 } else { 0.09 * depth.min(4) as f32 };
        let lift = if glides { 0.12 + 0.03 * (t * 1.6).sin() } else { -sink };
        if glides {
            self.glide(p, z, depth, size / z * wide, self.look(shade.pos), t);
        }
        // Схваченного держат обеими руками и тянут, откинувшись назад.
        let prey = shade.grip.and_then(|id| world.person(id)).map(|s| self.camera.to_screen(self.body(s)));
        let away = prey.map_or(0.0, |at| if at.x < p.x { 1.0 } else { -1.0 });
        let heave = away * (0.20 + 0.05 * (t * 7.0).sin());
        let pen = Pen { turn: heave, ..Pen::new(p + vec2(jerk * z, -lift * z), size) };
        let waterline = sink * z / size;
        let v = |x: f32, y: f32| vec2(x * wide, y * tall);
        for k in 0..7 {
            // Лохмотья, стелющиеся по земле.
            let x = (k as f32 - 3.0) * 0.13;
            let sway = (t * 2.3 + k as f32).sin() * 0.07;
            let tip = v(x * 1.7 + sway, -0.05 + 0.05 * (t * 3.0 + k as f32 * 2.0).sin());
            let (left, right) = (v(x - 0.12, 0.55), v(x + 0.12, 0.55));
            if sink > 0.0 {
                // Концы под водой: лохмотья обрываются у самой её кромки.
                let foot = |x: f32| vec2((x * 1.25 + 0.4 * sway) * wide, waterline);
                pen.shape(&[left, right, foot(x + 0.09), foot(x - 0.09)], body);
            } else {
                pen.shape(&[left, right, tip], body);
            }
        }
        pen.oval(v(0.0, 0.78), v(0.36, 0.44), body);
        if sink > 0.0 {
            self.lap(p, z, depth, sink, 0.62 * size / z * wide, self.look(shade.pos));
        }
        for side in [-1.0, 1.0] {
            let wave = (t * 2.0 + side).sin() * 0.06;
            let hand = match prey {
                Some(at) => {
                    // За плечо и за пояс.
                    let hold = at + vec2(away * (0.30 + 0.12 * side), -0.92 - 0.24 * side) * z;
                    Vec2::from_angle(-heave).rotate(hold - pen.at) * vec2(1.0, -1.0) / size
                }
                None if snuffer => v(side * (0.42 + 0.20 * rage), 0.80 + 0.50 * rage + wave),
                None => v(side * (0.45 + 0.50 * rage), 0.50 + 0.40 * rage + wave),
            };
            pen.limb(v(side * 0.25, 0.84), hand, if snuffer { 0.12 } else { 0.07 }, body);
            if snuffer {
                // Широкие ладони: ими накрывают пламя.
                pen.oval(hand, vec2(0.17, 0.14), body);
                continue;
            }
            for claw in [-0.5, 0.0, 0.5] {
                let dir = Vec2::from_angle(claw + if side > 0.0 { 0.2 } else { 2.94 });
                pen.limb(hand, hand + dir * 0.24, 0.03, body);
            }
        }
        if (t * 0.7).fract() > 0.04 {
            // У сильной глаза горят, у слабой едва тлеют.
            let fire = eye_fire(shade.might);
            let dim = 0.55 + 0.45 * fire;
            let glow = Color::new(0.85 + 0.15 * fire, 0.80 - 0.55 * rage, 1.0 - 0.75 * rage, 1.0);
            let glow = Color::new(glow.r * dim, glow.g * dim, glow.b * dim, 1.0);
            for side in [-1.0, 1.0] {
                let eye = v(side * 0.13, 0.90);
                // У гасящей глаза круглые, у хватающей — щели.
                let lid = if snuffer { vec2(0.075, 0.075) } else { vec2(0.065, 0.028 + 0.02 * rage) };
                pen.oval(eye, lid * (1.8 + 2.2 * fire), glow.with_alpha(0.06 + 0.10 * fire));
                pen.oval(eye, lid * (1.4 + 0.8 * fire), glow.with_alpha(0.10 + 0.22 * fire));
                pen.oval(eye, lid, glow);
            }
        }
        if snuffer {
            // Рот трубочкой: задувает.
            let puff = 0.05 + 0.06 * rage + 0.01 * (t * 5.0).sin();
            pen.oval(v(0.0, 0.62), vec2(puff, puff), Color::new(0.02, 0.01, 0.04, 1.0));
        } else if rage > 0.6 || shade.grip.is_some() {
            let grin = v(0.0, 0.68);
            for k in -3i32..=3 {
                let x = k as f32 * 0.05;
                let y = x * x * 2.0;
                let fang = [grin + vec2(x - 0.022, y), grin + vec2(x + 0.022, y), grin + vec2(x, y - 0.09)];
                pen.shape(&fang, Color::new(0.85, 0.80, 0.90, 1.0));
            }
        }
        for k in 0..(gone * 30.0) as usize {
            let own = |salt: i64| noise::hash01(shade.id as u64, k as i64, salt, 5);
            let rise = (self.time * (0.5 + 0.5 * own(0)) + own(1)).fract();
            let from = v((own(2) - 0.5) * 0.9, 0.15 + own(3));
            let at = from + vec2((self.time * 1.7 + k as f32).sin() * 0.08, rise * 0.8);
            pen.dot(at, 0.07 * (1.0 - rise), Color::new(0.16, 0.11, 0.24, 0.9 * (1.0 - rise)));
        }
    }
}

/// Полупрозрачные мазки портят и прозрачность самого кадра, и платформы показывают его по-разному.
/// Последним мазком кадр снова делают непрозрачным, не трогая цветов.
pub struct Seal(Material);

impl Seal {
    pub fn new() -> Self {
        use miniquad::{BlendFactor, BlendState, Equation};
        let vertex = "#version 100
attribute vec3 position;
uniform mat4 Model;
uniform mat4 Projection;
void main() { gl_Position = Projection * Model * vec4(position, 1); }";
        let fragment = "#version 100
void main() { gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0); }";
        let pipeline_params = PipelineParams {
            color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Zero, BlendFactor::One)),
            alpha_blend: Some(BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::Zero)),
            ..Default::default()
        };
        let params = MaterialParams { pipeline_params, ..Default::default() };
        Self(load_material(ShaderSource::Glsl { vertex, fragment }, params).expect("шейдер из двух строк"))
    }

    /// Звать, когда всё остальное уже нарисовано.
    pub fn draw(&self) {
        gl_use_material(&self.0);
        draw_rectangle(0.0, 0.0, screen_width(), screen_height(), BLACK);
        gl_use_default_material();
    }
}

/// Насколько ярко горят глаза тени такой силы, 0..1. Одинаково сильные и смотрят одинаково.
fn eye_fire(might: f32) -> f32 {
    ((might - 0.8) / 0.9).clamp(0.0, 1.0)
}

/// Место человека на его гексе: чуть в стороне, чтобы двое не слились в
/// одного, и ближе к зрителю, чтобы дерево не заслоняло того, кто его рубит.
fn stand(id: u32, pos: Hex) -> Vec2 {
    let aside = [-0.38, 0.38, 0.0, -0.55, 0.55][id as usize % 5];
    Vec2::from(pos.to_plane()) + vec2(aside, 0.30)
}

/// Где на гексе зверёк: в норе — у самого устья, а снаружи каждый чуть в своей стороне.
fn perch(b: &Beast) -> Vec2 {
    let mouth = vec2(beast::MOUTH.x, -beast::MOUTH.y);
    let aside = match b.mood {
        Mood::Hides | Mood::Sleeps => mouth,
        _ if b.pos == b.home => mouth + vec2(0.0, 0.12),
        _ => vec2([0.0, -0.22, 0.24][b.id as usize % 3], 0.34),
    };
    Vec2::from(b.pos.to_plane()) + aside
}

/// Где на гексе роюн: в лёжке перед кустом, а роет чуть позади вывернутой земли.
fn den(r: &Rooter) -> Vec2 {
    let aside = if r.pos == r.home { vec2(0.0, 0.34) } else { vec2(-0.16, 0.10) };
    Vec2::from(r.pos.to_plane()) + aside
}

/// Мелочь лежит на гексе не посередине, а где упала.
fn strewn(hex: Hex, salt: i64) -> Vec2 {
    let k = |n: i64| noise::hash01(823, hex.q as i64, hex.r as i64, 2 * salt + n) - 0.5;
    Vec2::from(hex.to_plane()) + vec2(0.9 * k(0), 0.8 * k(1))
}

/// Где на плоскости стоит мебель: лавки придвинуты к столу.
fn place(world: &World, pos: Hex) -> Vec2 {
    let at = Vec2::from(pos.to_plane());
    match (world.furniture_at(pos).map(|f| f.piece), world.table_by(pos)) {
        (Some(Piece::Bench), Some(table)) => at.lerp(table.to_plane().into(), 0.22),
        _ => at,
    }
}

/// Насколько здесь вода под ногами. На мосту сухо.
fn wading(world: &World, hex: Hex) -> u32 {
    if world.bridge(hex).is_some_and(|b| b.down()) { 0 } else { world.depth(hex).unwrap_or(0) }
}

/// Огонь глазами того, кто отбрасывает тень.
#[derive(Clone, Copy)]
struct Fire {
    at: Vec2,
    reach: f32,
    sway: f32,
    /// Факел в руках: тень за ним поворачивается.
    carried: bool,
}

/// Какую тень кладёт огонь: куда, во сколько ростов и насколько тёмную.
struct Cast {
    dir: Vec2,
    long: f32,
    dark: f32,
}

impl Fire {
    /// 0 — у самого огня, 1 — там, докуда он уже не достаёт.
    fn far(&self, p: Vec2, z: f32) -> f32 {
        (p - self.at).length() / (self.reach + z)
    }

    /// Свой факел тени не кладёт: он прямо над ногами.
    fn cast(&self, p: Vec2, z: f32) -> Option<Cast> {
        let (away, far) = (p - self.at, self.far(p, z));
        if far >= 1.0 || away.length() < 1.0 {
            return None;
        }
        // Пламя качается, и тень поворачивается за ним.
        let dir = Vec2::from_angle((self.sway - 1.0) * 0.8).rotate(away / away.length());
        Some(Cast { dir, long: (0.5 + 1.6 * far) * self.sway, dark: 0.40 * (1.0 - far).sqrt() })
    }
}

fn shadow(p: Vec2, radius: f32) {
    fading_shadow(p, radius, 1.0);
}

/// `left` — сколько от тени осталось, 0..1.
fn fading_shadow(p: Vec2, radius: f32, left: f32) {
    draw_ellipse(p.x, p.y, radius, radius * 0.45, 0.0, BLACK.with_alpha(0.30 * left));
}

/// Чем глубже, тем темнее. Одинаковая глубина везде выглядит одинаково.
fn water(depth: u32) -> Color {
    let t = depth as f32 / DEEPEST as f32;
    let mix = |shallow: f32, deep: f32| shallow + (deep - shallow) * t;
    Color::new(mix(0.33, 0.05), mix(0.56, 0.15), mix(0.70, 0.36), 1.0)
}

/// Расстояние от центра гекса до середины его стороны.
const APOTHEM: f32 = 0.866;
/// Ширина срезанного края у рва.
const BANK: f32 = 0.10;
const CUT: Color = Color::new(0.42, 0.31, 0.21, 1.0);
const PLANK: Color = Color::new(0.62, 0.46, 0.28, 1.0);
const ROPE: Color = Color::new(0.78, 0.68, 0.46, 1.0);
/// Высота поднятого моста.
const LIFT_HEIGHT: f32 = 1.05;
/// Насколько поднятый мост откинут от петель: долю своей длины.
const LIFT_LEAN: f32 = 0.30;
/// Сколько досок в мосту.
const PLANKS: u32 = 6;

/// Концы стороны гекса, общей с соседом `k`, в координатах пера.
fn edge(k: usize) -> (Vec2, Vec2) {
    let n = Hex::ORIGIN.neighbors()[k % 6].to_plane();
    let dir = vec2(n.0, -n.1).normalize();
    let (mid, along) = (dir * APOTHEM, dir.perp() * 0.5);
    (mid + along, mid - along)
}

/// Видно ли всё вокруг стороны `k`. У края мира земля растворяется во тьме, и кромка торчала бы из неё светлой чертой.
fn known(world: &World, hex: Hex, k: usize) -> bool {
    let around = hex.neighbors();
    [k + 5, k, k + 1].iter().all(|j| world.tile(around[j % 6]).is_some())
}

/// Мокрый берег вокруг лужи.
const MUD: Color = Color::new(0.33, 0.27, 0.21, 1.0);

fn ground(hex: Hex, tile: &Tile, depth: Option<u32>, time: f32) -> Color {
    let grain = 0.94 + 0.12 * noise::hash01(99, hex.q as i64, hex.r as i64, 0);
    let c = match tile.terrain {
        Terrain::Floor => soil::FLOOR,
        Terrain::Rock => Color::new(0.34, 0.33, 0.37, 1.0),
        Terrain::Water => {
            let (x, y) = hex.to_plane();
            // Во тьме вода застывает вместе со всем остальным.
            let t = if tile.dark_since.is_none() { time } else { 0.0 };
            // Рябь слабее, чем разница между соседними глубинами.
            let wave = 0.015 * (t * 1.6 + x * 0.9 + y * 0.6).sin();
            let c = match depth {
                Some(0) | None => return MUD,
                Some(depth) => water(depth),
            };
            return Color::new(c.r + wave, c.g + wave, c.b + wave, 1.0);
        }
        // Под деревом и кустом та же земля, что и на открытом месте.
        _ => tile.top().map_or(soil::FLOOR, soil::color),
    };
    Color::new(c.r * grain, c.g * grain, c.b * grain, 1.0)
}

/// Фронт волны, прошедшей столько шагов. От источника он круглый, у камня обрывается,
/// а обогнув угол, расходится дугой уже от него.
fn front(camera: &Camera, wave: &Wave, steps: f32, width: f32, c: Color) {
    const PIECES: u32 = 96;
    let mut corners: Vec<(Hex, f32)> = wave.ears.values().map(|e| (e.1, wave.ears[&e.1].0)).collect();
    corners.sort_by_key(|c| (c.0.q, c.0.r));
    corners.dedup_by_key(|c| c.0);
    for (corner, behind) in corners.into_iter().filter(|c| c.1 < steps) {
        let (at, radius) = (Vec2::from(corner.to_plane()), (steps - behind) * STEP);
        let point = |k: f32| at + Vec2::from_angle(k / PIECES as f32 * std::f32::consts::TAU) * radius;
        for k in 0..PIECES {
            let middle = point(k as f32 + 0.5);
            if wave.ears.get(&Hex::from_plane(middle.x, middle.y)).is_some_and(|e| e.1 == corner) {
                let (a, b) = (camera.to_screen(point(k as f32)), camera.to_screen(point(k as f32 + 1.0)));
                draw_line(a.x, a.y, b.x, b.y, width, c);
            }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_jumps_up_between_two_words() {
        let mut seat = Seat::default();
        seat.settle(true, true, 0.3);
        assert!(!seat.down, "присел на миг");
        seat.settle(true, true, 0.3);
        assert!(seat.down);
        seat.settle(false, true, 1.0);
        seat.settle(true, true, 0.1);
        seat.settle(false, true, 1.0);
        assert!(seat.down, "пауза коротка");
        seat.settle(false, true, 1.0);
        assert!(!seat.down, "разговор кончился");
        seat = Seat { down: true, waits: 0.0 };
        seat.settle(false, false, 0.3);
        assert!(seat.down, "мелочь");
        seat.settle(false, false, 0.3);
        assert!(!seat.down, "позвало дело");
    }

    #[test]
    fn the_stronger_the_shade_the_brighter_its_eyes() {
        assert_eq!(eye_fire(0.6), 0.0, "слабая едва тлеет");
        assert!(eye_fire(1.0) < eye_fire(1.3) && eye_fire(1.3) < eye_fire(1.6));
        assert_eq!(eye_fire(2.0), 1.0);
    }

    #[test]
    fn muted_paints_still_tell_things_apart() {
        let look = Look { brightness: 1.0, warmth: 1.0, tide: 0.0, pure: false };
        let far = |a: Color, b: Color| (a.to_vec() - b.to_vec()).length();
        let apart = |name: &str, all: Vec<Color>| {
            for (k, &a) in all.iter().enumerate() {
                for &b in &all[k + 1..] {
                    assert!(far(look.paint(a), look.paint(b)) > 0.08, "{name}: {}", far(look.paint(a), look.paint(b)));
                }
            }
        };
        apart("породы", Breed::all().map(produce::bark).to_vec());
        apart("листва", Breed::all().into_iter().step_by(2).map(produce::foliage).collect());
        apart("вода", (1..=DEEPEST).map(water).collect());
        for matter in tlr_sim::Matter::ALL {
            apart("почва", (0..3).map(|grade| soil::color(tlr_sim::Cube { matter, grade })).collect());
        }
        let red = Color::new(0.9, 0.2, 0.2, 1.0);
        assert!(far(look.pure().paint(red), look.paint(red)) > 0.1, "чистый цвет ярче");
    }

    #[test]
    fn the_farther_the_fire_the_longer_and_paler_the_shadow() {
        let fire = Fire { at: Vec2::ZERO, reach: 400.0, sway: 1.0, carried: false };
        let at = |x: f32| fire.cast(vec2(x, 0.0), 100.0);
        assert!(at(0.0).is_none(), "свой факел тени не кладёт");
        assert!(at(500.0).is_none(), "куда свет не достаёт, там и тени нет");
        let (near, far) = (at(100.0).unwrap(), at(400.0).unwrap());
        assert!(near.long < far.long && near.dark > far.dark);
        assert!(near.dir.x > 0.99, "тень ложится прочь от огня");
    }
}

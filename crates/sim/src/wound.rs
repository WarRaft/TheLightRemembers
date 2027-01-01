//! Рана — следствие того, как взялись за лезвие, или хватки тени. Отдохнувший, трезвый и согревшийся
//! при свете не режется: рука срывается от усталости, хмеля, холода, темноты и стёртого топора.
//!
//! В рану попадает грязь, и чем её больше и чем дольше она там, тем вернее рана воспалится, но может
//! и обойтись. Чистая вода грязь смывает, лужа только добавляет. Поначалу раны никто не моет, но кто пил
//! из реки, тот ополоснул руку заодно, и у него зажило чисто: так и догадываются.
//! Глубокая рана оставляет шрам на всю жизнь.
//! Сама рана не убивает: она отнимает силы, а губит только вместе с голодом или холодом (`care.rs`).

use crate::lore::Truth;
use crate::odds::{Chance, Glimpse, Law};
use crate::plan::Action;
use crate::soil::Matter;
use crate::wood::Cut;
use crate::{Aid, Goal, Hex, Item, Settler, Terrain, Thing, Tool, World, noise};

/// Как часто бросают кубик: не воспалилась ли.
const CHECK: u64 = 50;
/// Насколько глубока рана: у пореза — самое меньшее и сколько прибавляет неловкость, у когтей — при обычной силе.
const NICK: f32 = 18.0;
const GASH: f32 = 40.0;
const CLAW: f32 = 34.0;
/// Сколько здоровья уходит с кровью на единицу глубины.
const BLOOD: f32 = 0.25;
/// Сколько грязи попадает сразу: с дерева и камня, с когтей, с каждым шагом волоком и от возни с землёй.
const FROM_WORK: f32 = 0.35;
const FROM_CLAWS: f32 = 0.45;
const DRAGGED: f32 = 0.06;
const EARTHY: f32 = 0.20;
/// Меньше этого — рана чистая.
const CLEAN: f32 = 0.15;
/// Сколько грязи остаётся после чистой воды и после лужи, а кипячёная смывает всё.
const FROM_RIVER: f32 = 0.05;
const FROM_POOL: f32 = 0.60;
/// Какую долю дела делает один глоток: руки-то в воде.
const SPLASH: f32 = 0.10;
/// Мельче этого рана уже под коркой: грязь не попадёт.
const SCAB: f32 = 12.0;
/// Как быстро отпускает накопленное в чистой ране, за тик.
const EASE: f32 = 0.3;
/// Как заживает за тик: само и сколько прибавляет покой.
const KNIT: f32 = 0.008;
const KNIT_RESTING: f32 = 0.006;
/// Воспаление: каким начинается, как проходит за тик и до какого здоровья доводит.
const ONSET: f32 = 40.0;
const COOL: f32 = 0.006;
const COOL_RESTING: f32 = 0.005;
const DRAIN: f32 = 0.06;
const FLOOR: f32 = 45.0;
/// С такой глубины остаётся шрам.
const SCAR: f32 = 35.0;
const FEELING_TICKS: u64 = 200;
pub(crate) const WASH_TICKS: u32 = 50;
/// Промыв, рану не трогают хотя бы столько: треть дня.
const AGAIN: u64 = 1_600;

/// Рана на руке. Новая ложится поверх старой: их не считают.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wound {
    /// Насколько глубока сейчас и какой была, из 100.
    pub depth: f32,
    deepest: f32,
    /// Сколько в ней грязи, от 0 до 1, и сколько от неё накопилось.
    pub dirt: f32,
    foul: f32,
    /// Воспаление: 0 — нет, 100 — совсем плохо.
    pub fester: f32,
    festered: bool,
    /// Смыло ли грязь водой.
    washed: bool,
    /// Когда её промывали нарочно.
    washed_at: Option<u64>,
}

impl Wound {
    pub fn clean(&self) -> bool {
        self.dirt < CLEAN
    }

    pub fn sore(&self) -> bool {
        self.fester > 0.0
    }

    /// Вода уносит грязь или приносит свою: `rest` — сколько её останется, `share` — насколько тщательно моют.
    fn rinse(&mut self, rest: f32, share: f32) {
        let was = self.clean();
        // Чистую воду незачем бояться: грязнее от неё не станет.
        let rest = if rest < CLEAN { rest.min(self.dirt) } else { rest };
        self.dirt += (rest - self.dirt) * share;
        self.washed |= !was && self.clean();
    }
}

/// Отчего сорвалась рука: от 0 до 1 за каждую причину.
#[derive(Clone, Copy, Debug, Default)]
struct Clumsy {
    tired: f32,
    drunk: f32,
    numb: f32,
    dark: f32,
    blunt: f32,
}

impl Clumsy {
    fn all(self) -> f32 {
        (self.tired + self.drunk + self.numb + self.dark + self.blunt).min(1.0)
    }

    /// Главная причина словами.
    fn why(self) -> &'static str {
        let causes = [
            (self.tired, "усталая рука"),
            (self.drunk, "хмель в голове"),
            (self.numb, "пальцы не гнутся от холода"),
            (self.dark, "в темноте не видно"),
            (self.blunt, "топор стёрся и соскользнул"),
        ];
        causes.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map_or("", |c| c.1)
    }
}

/// Работа с лезвием или сколом.
fn edged(action: Action) -> bool {
    matches!(
        action,
        Action::Extract(Tool::Axe | Tool::Flake, ..)
            | Action::Extract(Tool::Stone, Thing::Rock, _)
            | Action::Hew(_)
            | Action::Whittle
    )
}

/// Насколько устал сверх половины сил.
fn weary(fatigue: f32) -> f32 {
    ((fatigue - 50.0) / 50.0).clamp(0.0, 1.0)
}

impl World {
    fn clumsy(&self, i: usize, action: Action) -> Clumsy {
        let s = &self.settlers[i];
        let axe = matches!(action, Action::Extract(Tool::Axe, ..));
        Clumsy {
            tired: weary(s.fatigue),
            drunk: s.drunkenness(),
            numb: ((s.chill - 50.0) / 50.0).clamp(0.0, 1.0),
            dark: if self.is_safe(s.pos) { 0.0 } else { 0.2 },
            blunt: if axe { 0.5 * (s.axe_wear - 0.5).max(0.0) } else { 0.0 },
        }
    }

    /// Дело сделано. Не порезался ли, пока делал, и не набилась ли в рану земля.
    pub(crate) fn mishap(&mut self, i: usize, action: Action) {
        let earthy = matches!(
            action,
            Action::Extract(_, Thing::Clay | Thing::Turf, _)
                | Action::Lay(Matter::Clay | Matter::Turf, ..)
                | Action::Sow(..)
                | Action::Till(_)
                | Action::Unearth(_)
                | Action::Hoard(..)
                | Action::Line(_)
                | Action::Unhoard(_)
        );
        if earthy {
            self.soil_wound(i, EARTHY);
        }
        if !edged(action) {
            return;
        }
        let why = self.clumsy(i, action);
        let all = why.all();
        let roll = noise::hash01(self.seed ^ 617, self.tick as i64, self.settlers[i].id as i64, 0);
        if roll >= self.odds(Chance::CutSelf) * all {
            return;
        }
        self.hurt(i, NICK + GASH * all, FROM_WORK);
        self.stats.cuts += 1;
        let s = &mut self.settlers[i];
        s.speech = Some(("Ай! Порезался", self.tick + 40));
        let name = s.name;
        self.log(format!("{name}: порез, {}", why.why()));
        let weary = why.tired > 0.0 && why.why() == "усталая рука";
        if weary {
            self.live_openly(i, crate::tale::Outcome::Cut);
        }
        let blames = weary && !self.settlers[i].holds(Truth::TiredCuts);
        if blames && self.dawns(i, Glimpse::Truth(Truth::TiredCuts), self.odds(Chance::CutLink)) {
            self.discover(i, Truth::TiredCuts, "догадка");
            self.settlers[i].speech = Some(("Рука устала, вот и сорвалась…", self.tick + 50));
        }
    }

    /// Тень вцепилась. Крепкая одежда бережёт кожу.
    pub(crate) fn claw(&mut self, i: usize, might: f32) {
        let s = &self.settlers[i];
        let armor: f32 = s.garments.iter().map(|g| g.kind.armor()).sum();
        let bare = (1.0 - armor).max(0.0);
        if noise::hash01(self.seed ^ 619, self.tick as i64, s.id as i64, 0) >= self.odds(Chance::Claw) * bare {
            return;
        }
        self.hurt(i, CLAW * might.clamp(0.6, 1.8), FROM_CLAWS);
        self.stats.clawed += 1;
        self.log(format!("{}: на руке следы когтей", self.settlers[i].name));
    }

    /// Новая рана или прежняя открылась глубже.
    pub(crate) fn hurt(&mut self, i: usize, depth: f32, dirt: f32) {
        let s = &mut self.settlers[i];
        s.health -= (BLOOD * depth).min((s.health - 1.0).max(0.0));
        let w = s.wound.get_or_insert_default();
        w.depth = (w.depth.max(depth) + 0.3 * w.depth.min(depth)).min(100.0);
        w.deepest = w.deepest.max(w.depth);
        w.dirt = w.dirt.max(dirt);
        (w.washed, w.washed_at) = (false, None);
    }

    /// В открытую рану попадает земля.
    pub(crate) fn soil_wound(&mut self, i: usize, by: f32) {
        if let Some(w) = self.settlers[i].wound.as_mut().filter(|w| w.depth > SCAB) {
            w.dirt = (w.dirt + by).min(1.0);
        }
    }

    /// Волокут по земле.
    pub(crate) fn scrape(&mut self, i: usize) {
        self.soil_wound(i, DRAGGED);
    }

    /// Пьёт с ладони, и рука в воде.
    pub(crate) fn splash(&mut self, i: usize, hex: Hex) {
        self.settlers[i].rinse_hands();
        self.settlers[i].splash_itch();
        let rest = if self.still(hex) { FROM_POOL } else { FROM_RIVER };
        if let Some(w) = &mut self.settlers[i].wound {
            w.rinse(rest, SPLASH);
        }
    }

    /// Промыть себе рану: в воде на этом гексе или кипячёной у костра.
    pub(crate) fn wash(&mut self, i: usize, hex: Option<Hex>) -> bool {
        match hex {
            Some(h) if self.tiles.get(&h).is_none_or(|t| t.terrain != Terrain::Water) => return false,
            Some(_) => {}
            None => match self.yard.boiled.checked_sub(1) {
                Some(left) => self.yard.boiled = left,
                None => return false,
            },
        }
        // Раны нет — значит, просто моет руки.
        let only_hands = self.settlers[i].wound.is_none() && self.settlers[i].ring_dose > 0.0;
        if only_hands {
            self.settlers[i].rinse_hands();
            self.settlers[i].scrub_itch();
            self.stats.scrubbed += 1;
            return true;
        }
        self.rinse_wound(i, hex)
    }

    /// Рану промыли водой, взятой отсюда, а без места — кипячёной.
    pub(crate) fn rinse_wound(&mut self, i: usize, from: Option<Hex>) -> bool {
        let rest = match from {
            Some(h) if self.still(h) => FROM_POOL,
            Some(_) => FROM_RIVER,
            None => 0.0,
        };
        let Some(w) = &mut self.settlers[i].wound else { return false };
        w.rinse(rest, 1.0);
        w.washed_at = Some(self.tick);
        self.settlers[i].rinse_hands();
        self.settlers[i].scrub_itch();
        self.stats.washed += 1;
        self.log(format!("{}: рана промыта", self.settlers[i].name));
        true
    }

    /// Рана за тик: от грязи может воспалиться, а чистая затягивается.
    pub(crate) fn knit(&mut self, i: usize) {
        let Some(mut w) = self.settlers[i].wound else { return };
        let (tick, id) = (self.tick, self.settlers[i].id);
        let pos = self.settlers[i].pos;
        let resting = self.settlers[i].asleep() || self.is_safe(pos) && self.to_fire(pos) <= 3;
        let rest = if resting { 1.0 } else { 0.0 };
        let nursed = self.eases(i, crate::Ail::Wound);
        if w.sore() {
            // Пока внутри грязь, жар спадает нехотя.
            w.fester = (w.fester - nursed * (COOL + rest * COOL_RESTING) * (1.0 - 0.6 * w.dirt)).max(0.0);
            let s = &mut self.settlers[i];
            if s.health > FLOOR {
                s.health = (s.health - DRAIN).max(FLOOR);
            }
            s.feel(("рану дёргает", -7.0), tick + FEELING_TICKS);
            let every = (700.0 - 3.0 * w.fester) as u64;
            if !s.asleep() && s.speech.is_none() && (tick + 67 * id as u64).is_multiple_of(every) {
                s.speech = Some(("Руку так и дёргает…", tick + 40));
            }
            if !w.sore() {
                (w.foul, w.dirt) = (0.0, w.dirt.min(FROM_RIVER));
            }
            s.wound = Some(w);
            return;
        }
        w.depth = (w.depth - nursed * (KNIT + rest * KNIT_RESTING)).max(0.0);
        w.foul = if w.depth > SCAB && !w.clean() { w.foul + w.dirt } else { (w.foul - EASE).max(0.0) };
        self.settlers[i].wound = Some(w);
        if w.depth > SCAB {
            self.settlers[i].feel(("рана болит", -4.0), tick + FEELING_TICKS);
        }
        if w.depth <= 0.0 {
            return self.heal(i, w);
        }
        let odds = self.odds(Chance::Fester) * (w.foul / self.law(Law::FesterDose)).powi(2);
        if tick.is_multiple_of(CHECK) && noise::hash01(self.seed ^ 631, tick as i64, id as i64, 0) < odds {
            self.inflame(i);
        }
    }

    /// Воспалилась. Вспомнит ли человек про грязь, решает бросок, а с каждым разом это вернее.
    pub(crate) fn inflame(&mut self, i: usize) {
        let s = &mut self.settlers[i];
        let Some(w) = &mut s.wound else { return };
        (w.fester, w.festered, w.foul) = (ONSET, true, 0.0);
        s.speech = Some(("Рука горит…", self.tick + 40));
        let name = s.name;
        self.stats.festered += 1;
        self.log(format!("{name}: рана покраснела и горит"));
        if self.settlers[i].holds(Truth::DirtFesters)
            || !self.dawns(i, Glimpse::Truth(Truth::DirtFesters), self.odds(Chance::FesterLink))
        {
            return;
        }
        self.discover(i, Truth::DirtFesters, "догадка");
        self.settlers[i].speech = Some(("Это грязь в ней…", self.tick + 40));
    }

    /// Затянулась. У кого грязь смыло водой, тот может понять, почему обошлось.
    fn heal(&mut self, i: usize, w: Wound) {
        let s = &mut self.settlers[i];
        s.wound = None;
        let scarred = w.deepest >= SCAR || w.festered;
        s.scars = s.scars.saturating_add(scarred as u8);
        let name = s.name;
        self.log(format!("{name}: рана зажила{}", if scarred { ", остался шрам" } else { "" }));
        let wonders = w.washed && !w.festered && !self.settlers[i].holds(Truth::WashHeals);
        if wonders && self.dawns(i, Glimpse::Truth(Truth::WashHeals), self.odds(Chance::WashLink)) {
            self.discover(i, Truth::WashHeals, "наблюдение");
            self.settlers[i].speech = Some(("Вода смыла грязь, и зажило чисто!", self.tick + 50));
        }
    }

    /// Нужна ли этому человеку вода для раны, и знает ли он об этом.
    pub(crate) fn needs_wash(&self, i: usize) -> bool {
        let s = &self.settlers[i];
        self.wants_rinse(s) && (s.holds(Truth::DirtFesters) || s.holds(Truth::WashHeals))
    }

    /// Грязна ли рана и давно ли её промывали.
    pub(crate) fn wants_rinse(&self, s: &Settler) -> bool {
        s.wound.is_some_and(|w| {
            let lately = w.washed_at.is_some_and(|at| self.tick < at + AGAIN);
            !w.clean() && !lately && (w.depth > SCAB || w.sore())
        })
    }

    /// Промыть рану. Кто опасается лужи, в ней не моет, а ждёт кипячёной.
    pub(crate) fn weigh_wash(&self, i: usize, options: &mut Vec<(Goal, f32)>) {
        let s = &self.settlers[i];
        // Когда воду уже несут, её ждут.
        if !self.needs_wash(i) || self.expects(s.id, Aid::Wash(None)) {
            return;
        }
        if self.yard.boiled > 0 {
            return options.push((Goal::Wash(None), 0.8));
        }
        match self.water_for(s) {
            Some((_, true)) if s.holds(Truth::StillGripes) => {}
            Some((hex, _)) => options.push((Goal::Wash(Some(hex)), 0.8)),
            None => {}
        }
    }

    /// Кто знает, что усталая рука срывается, откладывает топор до утра. Но не когда гаснет огонь.
    pub(crate) fn mind_the_edge(&self, i: usize, options: &mut [(Goal, f32)]) {
        let s = &self.settlers[i];
        let weary = weary(s.fatigue);
        if weary == 0.0 || !s.holds(Truth::TiredCuts) || self.fire_is_dying() {
            return;
        }
        let sharp = |g: Goal| matches!(g, Goal::Fell(_) | Goal::Gather(Item::Wood(Cut::Bark | Cut::Billet), _));
        for (_, score) in options.iter_mut().filter(|o| sharp(o.0)) {
            *score *= 1.0 - 0.8 * weary;
        }
    }
}

//! Уговоры: правила, которые вырастают из обид.
//!
//! Из-за одного и того же ссорятся раз, другой, третий, и кому-то надоедает: «давайте договоримся».
//! Решают те, кто рядом и не спит, каждый по тому, что ему дорого. Не набралось согласных —
//! всё остаётся как было, до новых ссор.
//!
//! Кто согласился, держит слово перед всеми, а не перед одним обиженным. Несогласный уговор знает,
//! но живёт по-своему, пока его не пристыдят. Нарушение задевает каждого, кто договаривался.
//! Новенькому прощают: он не знал. Ему говорят, как тут принято, и дальше спрос общий.
//! Хранится уговор только в людях: не осталось тех, кто помнит, — нет и правила.

use crate::hex::Hex;
use crate::house::Piece;
use crate::odds::Law;
use crate::society::{Deed, IN_SIGHT};
use crate::{Goal, Settler, World};

/// Как далеко слышно, что зовут договариваться.
const CALL: u32 = 14;
/// Насколько надо склоняться, чтобы сказать «да».
const YES: f32 = 0.25;
const TEND_TICKS: u64 = 100;
const FEELING_TICKS: u64 = 1_500;
/// За одну оплошность стыдят один раз.
const SHAME_TICKS: u64 = 800;
/// Тише этого — шаги и тихая работа, а не шум.
const LOUD: u32 = 4;
/// Кому шумное веселье настолько не по душе, при том и не гремят.
const HATES_DIN: f32 = -4.0;
/// С этого голода уже не до уговоров, и с этого чужой голод замечают.
const DESPERATE: f32 = 75.0;
const HUNGRY: f32 = 45.0;

/// Уговор в памяти одного человека.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pact {
    pub deed: Deed,
    /// Держит ли слово или только знает, что так решили.
    pub agreed: bool,
    /// До какого тика за это уже пристыдили.
    pub(crate) shamed: u64,
}

impl Deed {
    /// О чём можно договориться и как это звучит. Об остальном не договариваются: крик — уже не выбор.
    pub fn rule(self) -> Option<&'static str> {
        Some(match self {
            Deed::Noise => "у спящих не шумят",
            Deed::Brushoff => "не до разговора — так и скажи",
            Deed::Song => "при любящих тишину не гремят",
            Deed::Snatch => "чужое любимое не доедают",
            Deed::LastPortion => "последнее — тому, кто голоднее",
            Deed::Seat => "на чужое место не садятся",
            Deed::Reckless => "под прилив за свет не ходят",
            Deed::SleptOnPost => "на посту не спят",
            Deed::Carefree => "сперва костёр, потом веселье",
            Deed::Tease => "обидно не шутят",
            Deed::OwnTaste => "варят то, что едят все",
            Deed::Pamper => "зверька не кормят",
            Deed::Shoo => "зверька не гоняют",
            Deed::Fatten => "большого зверя не кормят",
            Deed::Rout => "большого зверя не гонят",
            Deed::Litter => "гниль у двора не бросают",
            _ => return None,
        })
    }

    /// Уговор, с которым этот не ужился бы.
    fn contrary(self) -> Option<Deed> {
        match self {
            Deed::Pamper => Some(Deed::Shoo),
            Deed::Shoo => Some(Deed::Pamper),
            Deed::Fatten => Some(Deed::Rout),
            Deed::Rout => Some(Deed::Fatten),
            _ => None,
        }
    }
}

impl Settler {
    /// Держит ли слово не делать этого.
    pub fn abides(&self, deed: Deed) -> bool {
        self.pacts.iter().any(|p| p.deed == deed && p.agreed)
    }

    pub(crate) fn knows_pact(&self, deed: Deed) -> bool {
        self.pacts.iter().any(|p| p.deed == deed)
    }

    /// Какие уговоры знает.
    pub fn pacts(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.pacts.iter().filter_map(|p| Some((if p.agreed { "Уговор" } else { "Не согласен" }, p.deed.rule()?)))
    }

    pub(crate) fn hates_din(&self) -> bool {
        self.verdict(Deed::Song) < HATES_DIN
    }

    fn accept(&mut self, deed: Deed, agreed: bool) {
        match self.pacts.iter_mut().find(|p| p.deed == deed) {
            Some(p) => p.agreed |= agreed,
            None => self.pacts.push(Pact { deed, agreed, shamed: 0 }),
        }
    }
}

impl World {
    /// Уговоры, которые кто-то ещё помнит.
    pub fn rules(&self) -> &[Deed] {
        &self.rules
    }

    /// Опять поссорились из-за этого. Когда надоест, обиженный зовёт договориться.
    pub(crate) fn recur(&mut self, i: usize, deed: Deed) {
        let settled = |d: Deed| self.rules.contains(&d);
        if deed.rule().is_none() || settled(deed) || deed.contrary().is_some_and(settled) {
            return;
        }
        let heat = match self.sores.iter_mut().find(|s| s.0 == deed) {
            Some(s) => {
                s.1 += 1.0;
                s.1
            }
            None => {
                self.sores.push((deed, 1.0));
                1.0
            }
        };
        if heat >= self.law(Law::QuarrelsEnough) {
            self.council(i, deed);
        }
    }

    /// Насколько человек за то, чтобы так больше не делали: своё мнение и немного того, кто просит.
    fn leans(&self, s: &Settler, deed: Deed, asker: u32) -> f32 {
        let favour = if s.id == asker { 0.3 } else { self.regard(s.id, asker).liking / 200.0 };
        -s.verdict(deed) / 10.0 + favour
    }

    fn council(&mut self, i: usize, deed: Deed) {
        let Some(rule) = deed.rule() else { return };
        let (asker, name, pos) = (self.settlers[i].id, self.settlers[i].name, self.settlers[i].pos);
        let hears = |s: &Settler| {
            !s.asleep()
                && s.spell.is_none()
                && (s.outburst.is_none() || s.id == asker)
                && self.is_safe(s.pos)
                && s.pos.distance(pos) <= CALL
        };
        let here: Vec<(usize, bool)> = (0..self.settlers.len())
            .filter(|&k| hears(&self.settlers[k]))
            .map(|k| (k, self.leans(&self.settlers[k], deed, asker) >= YES))
            .collect();
        // Решать за тех, кого нет, не годится: подождут, пока соберётся хотя бы половина.
        if here.len() < 2 || here.len() * 2 < self.settlers.len() {
            return;
        }
        let ayes = here.iter().filter(|h| h.1).count();
        let settled = ayes >= 2 && ayes * 2 > here.len();
        let until = self.tick + 60;
        for &(k, yes) in &here {
            let s = &mut self.settlers[k];
            s.speech = Some(match (k == i, yes) {
                (true, _) => ("Давайте договоримся!", until),
                (_, true) => ("И то верно", until),
                (_, false) => ("Ну уж нет", until),
            });
            if settled {
                s.accept(deed, yes);
                if yes {
                    s.feel(("договорились", 6.0), self.tick + FEELING_TICKS);
                }
            }
        }
        if settled {
            self.sores.retain(|s| s.0 != deed);
            self.rules.push(deed);
            self.stats.pacts += 1;
            self.log(format!("Уговор: {rule}"));
        } else {
            for s in self.sores.iter_mut().filter(|s| s.0 == deed) {
                s.1 *= 0.5;
            }
            self.log(format!("{name} зовёт договориться, но зря: {rule}"));
        }
    }

    /// Сделано то, о чём договорились этого не делать. Возвращает поправку к суду: какую
    /// обиду чувствует каждый, кто договаривался, и во сколько раз мягче, если человек не знал или старался.
    pub(crate) fn breach(&mut self, i: usize, deed: Deed, witnesses: &[usize]) -> (f32, f32) {
        let Some(rule) = deed.rule() else { return (0.0, 1.0) };
        let doer = &self.settlers[i];
        if deed == Deed::Noise && doer.din() < LOUD {
            // Не топать совсем нельзя: видно, что старался.
            return (0.0, if doer.abides(deed) { 0.4 } else { 1.0 });
        }
        if deed == Deed::Song && !witnesses.iter().any(|&w| self.settlers[w].hates_din()) {
            return (0.0, 1.0);
        }
        let Some(&keeper) = witnesses.iter().find(|&&w| self.settlers[w].abides(deed)) else { return (0.0, 1.0) };
        let (knew, name, now) = (self.settlers[i].knows_pact(deed), self.settlers[i].name, self.tick);
        self.settlers[i].accept(deed, true);
        if let Some(p) = self.settlers[i].pacts.iter_mut().find(|p| p.deed == deed) {
            if now < p.shamed {
                return (0.0, 0.4);
            }
            p.shamed = now + SHAME_TICKS;
        }
        if !knew {
            let teacher = &mut self.settlers[keeper];
            teacher.speech = Some(("У нас так не делают", now + 50));
            let teacher = teacher.name;
            self.stats.pacts_told += 1;
            self.log(format!("{teacher} объясняет, как тут принято: {rule} ({name})"));
            return (0.0, 0.4);
        }
        self.settlers[i].feel(("стыдно перед всеми", -5.0), now + FEELING_TICKS);
        self.stats.breaches += 1;
        self.log(format!("{name} нарушает уговор: {rule}"));
        (self.law(Law::PactWeight), 1.0)
    }

    /// Старые ссоры забываются, а уговор живёт, пока его помнит хоть кто-то.
    pub(crate) fn tend_pacts(&mut self) {
        if !self.tick.is_multiple_of(TEND_TICKS) {
            return;
        }
        let fade = 0.5f32.powf(TEND_TICKS as f32 / self.law(Law::SoreFades));
        self.sores.iter_mut().for_each(|s| s.1 *= fade);
        self.sores.retain(|s| s.1 > 0.1);
        let lost: Vec<Deed> =
            self.rules.iter().copied().filter(|&d| !self.settlers.iter().any(|s| s.abides(d))).collect();
        for deed in lost {
            self.rules.retain(|&d| d != deed);
            if let Some(rule) = deed.rule() {
                self.log(format!("Уговор больше никто не помнит: {rule}"));
            }
        }
    }

    /// Во сколько раз меньше тянет к музыке того, кто дал слово не греметь при любящих тишину.
    pub(crate) fn restraint(&self, s: &Settler, goal: Goal) -> f32 {
        let music = match goal {
            Goal::Drum | Goal::Join(_) | Goal::Chant(_) => true,
            Goal::Pastime(_) | Goal::Talk(..) => goal.din() >= LOUD,
            _ => false,
        };
        let minds = |o: &Settler| o.id != s.id && !o.asleep() && o.pos.distance(s.pos) <= IN_SIGHT && o.hates_din();
        let held = music && s.abides(Deed::Song) && !s.merry() && self.settlers.iter().any(minds);
        if held { 0.1 } else { 1.0 }
    }

    /// Оставит ли последнюю еду тому, кто голоднее. Когда самому совсем плохо, уже нет.
    pub(crate) fn leaves_last(&self, s: &Settler) -> bool {
        let hungrier = |o: &Settler| {
            o.id != s.id && o.hunger > HUNGRY && o.hunger > s.hunger && !o.asleep() && self.is_safe(o.pos)
        };
        s.abides(Deed::LastPortion) && s.hunger < DESPERATE && self.meals() <= 1.0 && self.settlers.iter().any(hungrier)
    }

    /// Чужое ли это место для того, кто обещал не садиться на чужое.
    pub(crate) fn spoken_for(&self, s: &Settler, seat: Hex) -> bool {
        let others = |f: &crate::Furniture| {
            f.pos == seat && f.piece == Piece::Bench && f.owner.is_some_and(|id| id != s.id && self.around(id))
        };
        s.abides(Deed::Seat) && self.furniture.iter().any(others)
    }

    /// Дома ли этот человек и не спит ли.
    fn around(&self, id: u32) -> bool {
        self.person(id).is_some_and(|o| !o.asleep() && o.pos.distance(self.yard.pos) <= IN_SIGHT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Truth;

    /// Четверо у костра; первым троим покой дорог, последнему всё равно.
    fn camp() -> World {
        let mut world = World::new(5);
        while world.settlers.len() < 4 {
            let mut s = world.settlers[0].clone();
            s.id = world.fresh_id();
            world.settlers.push(s);
        }
        world.settlers.truncate(4);
        let face = |quiet: bool| {
            (0..10_000u64)
                .find(|&f| {
                    let mut s = Settler::new(1, 1, Hex::new(1, 0));
                    (s.face, s.traits) = (f, [crate::settler::Trait::Kind; 2]);
                    if quiet { s.verdict(Deed::Noise) < -7.0 } else { s.verdict(Deed::Noise) > -1.5 }
                })
                .unwrap()
        };
        for (k, (s, pos)) in world.settlers.iter_mut().zip(Hex::ORIGIN.neighbors()).enumerate() {
            (s.pos, s.face, s.traits) = (pos, face(k < 3), [crate::settler::Trait::Kind; 2]);
        }
        world
    }

    fn quarrel_until_settled(world: &mut World) -> u32 {
        (1..10)
            .find(|_| {
                world.recur(0, Deed::Noise);
                !world.rules().is_empty()
            })
            .expect("так и не договорились")
    }

    #[test]
    fn quarrels_over_the_same_thing_grow_into_a_pact() {
        let mut world = camp();
        // Одна ссора — ещё не повод для правила.
        assert!(quarrel_until_settled(&mut world) > 1);
        assert_eq!(world.rules(), [Deed::Noise]);
        assert!(world.settlers[..3].iter().all(|s| s.abides(Deed::Noise)));
        // Кому всё равно, тот знает, но слова не давал.
        assert!(world.settlers[3].knows_pact(Deed::Noise) && !world.settlers[3].abides(Deed::Noise));
        // Держат слово, даже не зная, что шум будит.
        let sleeper = &mut world.settlers[1];
        (sleeper.plan, sleeper.work) = ([crate::Action::Sleep].into(), 1);
        for k in [0, 3] {
            world.settlers[k].truths.retain(|t| t.0 != Truth::NoiseWakes);
        }
        assert!(world.would_disturb(&world.settlers[0]) && !world.would_disturb(&world.settlers[3]));
        // О крике не договариваются.
        for _ in 0..9 {
            world.recur(0, Deed::Shout);
        }
        assert_eq!(world.rules().len(), 1);
    }

    #[test]
    fn without_a_majority_nothing_is_settled() {
        let mut world = camp();
        let careless = world.settlers[3].face;
        world.settlers[1].face = careless;
        world.settlers[2].face = careless;
        for _ in 0..9 {
            world.recur(0, Deed::Noise);
        }
        assert!(world.rules().is_empty() && world.settlers.iter().all(|s| s.pacts.is_empty()));
    }

    #[test]
    fn a_breach_hurts_everyone_but_the_newcomer_is_told_first() {
        let mut world = camp();
        quarrel_until_settled(&mut world);
        let new = world.settlers.len() - 1;
        world.settlers[new].pacts.clear();
        let hurt = |w: &World| w.settlers[..3].iter().map(|s| s.hurt_by(w.settlers[new].id)).sum::<f32>();
        // Шагов уговор не касается, а вот стук — другое дело.
        world.deed(new, Deed::Noise, None);
        assert!(!world.settlers[new].knows_pact(Deed::Noise));
        world.settlers.iter_mut().for_each(|s| s.grudges.clear());
        (world.settlers[new].plan, world.settlers[new].work) = ([crate::Action::Forge].into(), 1);
        world.deed(new, Deed::Noise, None);
        let first = hurt(&world);
        assert!(world.stats.breaches == 0 && world.settlers[new].abides(Deed::Noise));
        world.settlers.iter_mut().for_each(|s| s.grudges.clear());
        world.tick += SHAME_TICKS;
        world.deed(new, Deed::Noise, None);
        assert!(world.stats.breaches == 1 && hurt(&world) > 2.0 * first);
        assert!(world.settlers[..3].iter().all(|s| s.hurt_by(world.settlers[new].id) > 0.0));
    }

    #[test]
    fn a_pact_dies_with_those_who_remember_it() {
        let mut world = camp();
        quarrel_until_settled(&mut world);
        world.tick = 100;
        world.tend_pacts();
        assert_eq!(world.rules().len(), 1);
        world.settlers.drain(..3);
        world.tend_pacts();
        assert!(world.rules().is_empty());
    }
}

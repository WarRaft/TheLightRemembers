//! Породы деревьев. По коре и кроне их различают сразу, а жарко ли горит
//! порода, не знает никто, пока не бросит полено в огонь. Жар выпадает
//! один раз на мир, по нормальному распределению: обычно средний, но бывает
//! и крайний, поэтому заранее дрова во время не пересчитать.

use crate::lore::{Source, Truth};
use crate::{Settler, World, noise};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bark {
    Pale,
    Dark,
    Red,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crown {
    Sharp,
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breed {
    pub bark: Bark,
    pub crown: Crown,
}

/// Поленья по породам, по `Breed::index`.
pub type Logs = [u32; Breed::COUNT];

impl Breed {
    pub const COUNT: usize = 6;

    pub fn all() -> [Breed; Self::COUNT] {
        std::array::from_fn(|i| Breed {
            bark: [Bark::Pale, Bark::Dark, Bark::Red][i / 2],
            crown: [Crown::Sharp, Crown::Round][i % 2],
        })
    }

    pub fn index(self) -> usize {
        self.bark as usize * 2 + self.crown as usize
    }

    /// Порода, выросшая на месте. Каких-то в мире много, какие-то редкость.
    pub(crate) fn sprout(seed: u64, roll: f32) -> Breed {
        let share = |b: Breed| 0.05 + noise::hash01(seed ^ 239, b.index() as i64, 0, 0).powi(2);
        let mut left = roll * Self::all().map(share).iter().sum::<f32>();
        let grown = Self::all().into_iter().find(|&b| {
            left -= share(b);
            left < 0.0
        });
        grown.unwrap_or(Breed { bark: Bark::Dark, crown: Crown::Sharp })
    }

    pub fn label(self) -> String {
        let bark = match self.bark {
            Bark::Pale => "светлая кора",
            Bark::Dark => "тёмная кора",
            Bark::Red => "рыжая кора",
        };
        let crown = match self.crown {
            Crown::Sharp => "острая крона",
            Crown::Round => "круглая крона",
        };
        format!("{bark} и {crown}")
    }
}

/// Сколько горит полено этой породы, если обычное — единица.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat(pub f32);

impl Heat {
    /// Выпадает один раз, при сотворении мира. Чаще среднее, но края возможны.
    pub(crate) fn all(seed: u64) -> [Heat; Breed::COUNT] {
        std::array::from_fn(|i| Heat((1.0 + 0.28 * noise::normal(seed ^ 241, i as i64, 0, 0)).clamp(0.35, 1.65)))
    }

    pub fn label(&self) -> &'static str {
        match self.0 {
            h if h < 0.6 => "вспыхивает и гаснет",
            h if h < 0.85 => "быстро прогорает",
            h if h < 1.15 => "горит ровно",
            h if h < 1.4 => "горит долго",
            _ => "горит очень долго",
        }
    }
}

/// Что человек знает о породе.
#[derive(Clone, Copy, Debug)]
pub struct Ember {
    pub breed: Breed,
    pub heat: Heat,
    /// Кто рассказал; `None` — видел сам.
    pub told_by: Option<u32>,
}

impl Settler {
    pub fn ember(&self, breed: Breed) -> Option<&Ember> {
        self.embers.iter().find(|e| e.breed == breed)
    }

    /// Вынуть из кучи столько поленьев: в огонь — самые жаркие из знакомых,
    /// а на поделки — те, которых не жалко.
    fn choose(&self, pile: &mut Logs, n: u32, for_fire: bool) -> Logs {
        let mut order = Breed::all();
        let sign = if for_fire { -1.0 } else { 1.0 };
        let hope = |b: Breed| sign * self.ember(b).map_or(1.0, |e| e.heat.0);
        order.sort_by(|&a, &b| hope(a).total_cmp(&hope(b)));
        let (mut taken, mut left) = (Logs::default(), n);
        for b in order.map(Breed::index) {
            let some = left.min(pile[b]);
            pile[b] -= some;
            taken[b] += some;
            left -= some;
        }
        taken
    }
}

impl World {
    /// Взять дрова из общей кучи.
    pub(crate) fn take_logs(&mut self, i: usize, n: u32, for_fire: bool) {
        let logs = self.settlers[i].choose(&mut self.woodpile, n, for_fire);
        self.settlers[i].logs = logs;
    }

    pub(crate) fn spend_logs(&mut self, i: usize, n: u32, for_fire: bool) -> Logs {
        let mut held = self.settlers[i].logs;
        let spent = self.settlers[i].choose(&mut held, n, for_fire);
        self.settlers[i].logs = held;
        spent
    }

    /// Бросить поленья в огонь одно за другим, пока есть куда. Возвращает, сколько
    /// ушло и сколько это дало огня.
    pub(crate) fn kindle(&mut self, i: usize, n: u32, space: f32) -> (u32, f32) {
        // Кто видит, как дрова занимаются, тому объяснять уже не нужно.
        let pos = self.settlers[i].pos;
        for s in self.settlers.iter_mut().filter(|s| s.pos.distance(pos) <= 4 && !s.asleep()) {
            s.realize(Truth::WoodBurns, Source::Seen);
        }
        let (mut used, mut fire) = (0, 0.0);
        while used < n && (used == 0 || fire + 0.5 <= space) {
            let logs = self.spend_logs(i, 1, true);
            let breed = Breed::all().into_iter().find(|b| logs[b.index()] > 0).unwrap_or(Breed::all()[0]);
            let heat = self.heats[breed.index()];
            let unheard = self.settlers.iter().all(|s| s.ember(breed).is_none());
            fire += heat.0;
            used += 1;
            self.stats.burnt += 1;
            let s = &mut self.settlers[i];
            if s.ember(breed).is_none_or(|e| e.told_by.is_some()) {
                s.embers.retain(|e| e.breed != breed);
                s.embers.push(Ember { breed, heat, told_by: None });
                let name = s.name;
                if unheard {
                    self.log(format!("{name}, новые дрова: {} = {}", breed.label(), heat.label()));
                }
            }
        }
        (used, fire)
    }

    /// Порода, о которой первый знает, а второй нет.
    pub(crate) fn ember_for(&self, from: &Settler, to: &Settler) -> Option<Ember> {
        from.embers.iter().find(|e| to.ember(e.breed).is_none()).copied()
    }

    pub(crate) fn teach_wood(&mut self, from: usize, to: usize, ember: Ember) {
        let (teacher, name) = (self.settlers[from].id, self.settlers[from].name);
        self.settlers[to].embers.push(Ember { told_by: Some(teacher), ..ember });
        self.stats.taught += 1;
        let pupil = self.settlers[to].name;
        self.log(format!("{name} и {pupil}, о дровах: {} = {}", ember.breed.label(), ember.heat.label()));
    }
}

//! Породы деревьев. По коре и кроне их различают сразу, а жарко ли горит
//! порода, не знает никто, пока не бросит полено в огонь. Жар выпадает
//! один раз на мир, по нормальному распределению: обычно средний, но бывает
//! и крайний, поэтому заранее дрова во время не пересчитать.

use crate::lore::{Fuel, Truth};
use crate::settler::TORCH_TICKS;
use crate::{Item, Settler, World, noise};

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

impl crate::World {
    /// Сколько брёвен даёт поваленный ствол. Закон мира, свой у каждой породы:
    /// одинаковые с виду деревья дают одинаково.
    pub fn trunk_logs(&self, breed: Breed) -> u32 {
        crate::odds::Law::TrunkLogs.whole(self.seed, breed.index() as i64)
    }
}

/// Столько палок оставляют на факелы.
/// Меньше стольких тиков в горелой палке — это уже огарок, в дорогу с ним не выходят.
pub(crate) const STUB: u32 = TORCH_TICKS / 2;
pub(crate) const TORCH_STICKS: u32 = 4;

/// Что делают из дерева. Чем крупнее, тем дольше горит и тем труднее нести.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Stick,
    Billet,
    Log,
    Plank,
    /// Кора, снятая сколом: на ней вырезают знаки.
    Bark,
}

/// Из бревна поленьев выходит меньше, чем в нём было огня: остальное — щепа.
pub(crate) const BILLETS_PER_LOG: u32 = 4;

impl Cut {
    pub const ALL: [Cut; 5] = [Cut::Stick, Cut::Billet, Cut::Log, Cut::Plank, Cut::Bark];

    /// Сколько в этом огня у средней породы. Бревно — как дюжина палок.
    pub fn fire(self) -> f32 {
        match self {
            Cut::Stick => 0.5,
            Cut::Billet => 1.25,
            Cut::Log => 6.0,
            Cut::Plank => 0.8,
            Cut::Bark => 0.3,
        }
    }

    pub(crate) fn fits(self, hands: u32) -> u32 {
        match self {
            Cut::Stick => 8 * hands,
            Cut::Billet | Cut::Plank | Cut::Bark => 4 * hands,
            Cut::Log => hands / 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Cut::Stick => "палки",
            Cut::Billet => "поленья",
            Cut::Log => "бревно",
            Cut::Plank => "доски",
            Cut::Bark => "кора",
        }
    }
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

/// Во сколько раз эта порода горит дольше средней.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat(pub f32);

impl Heat {
    /// Выпадает один раз, при сотворении мира. Чаще среднее, но края возможны.
    pub(crate) fn all(seed: u64) -> [Heat; Breed::COUNT] {
        std::array::from_fn(|i| Heat(crate::odds::Law::WoodHeat.of(seed, i as i64)))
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
    /// Каких пород дерево в руках. Горят они по-разному, поэтому и видно их должно быть.
    pub fn held_breeds(&self, rows: u32) -> Vec<Breed> {
        spread(&self.logs, rows)
    }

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

/// Породы кучи, разложенные на `rows` штук: каких больше, те и видны чаще.
fn spread(pile: &Logs, rows: u32) -> Vec<Breed> {
    let total: u32 = pile.iter().sum();
    let nth = |n: u32| {
        let mut seen = 0;
        Breed::all().into_iter().find(|b| {
            seen += pile[b.index()];
            seen > n
        })
    };
    let rows = rows.min(total);
    (0..rows).filter_map(|k| nth((2 * k + 1) * total / (2 * rows))).collect()
}

impl World {
    /// Какие породы лежат в запасе.
    pub fn stocked_breeds(&self, cut: Cut, rows: u32) -> Vec<Breed> {
        spread(&self.yard.woodpile[cut as usize], rows)
    }

    /// Сколько дерева в запасе, если мерить огнём. Доски жечь жалко.
    pub(crate) fn firewood(&self) -> f32 {
        let cuts = [Cut::Stick, Cut::Billet, Cut::Log];
        cuts.map(|c| self.stock(Item::Wood(c)) as f32 * c.fire()).iter().sum()
    }

    /// Чем человек стал бы кормить такой огонь: что уже в руках, а из запаса — сперва то,
    /// что дольше горит. Немного палок берегут на факелы.
    pub(crate) fn fuel_for(&self, s: &Settler, space: f32) -> Option<(Cut, u32)> {
        let enough = |cut: Cut, have: u32| {
            let n = ((space / cut.fire()) as u32).clamp(1, cut.fits(s.free_hands()).max(1));
            Some((cut, n.min(have)))
        };
        if let Some((item, have)) = s.carry {
            let Item::Wood(cut) = item else { return None };
            return enough(cut, have);
        }
        let have = |cut| self.stock(Item::Wood(cut));
        if have(Cut::Log) > 0 && space >= Cut::Log.fire() * 0.8 && s.free_hands() == 2 {
            return Some((Cut::Log, 1));
        }
        let spare = have(Cut::Stick).saturating_sub(TORCH_STICKS);
        let order = [(Cut::Stick, spare), (Cut::Billet, have(Cut::Billet)), (Cut::Stick, have(Cut::Stick))];
        let (cut, have) = order.into_iter().find(|o| o.1 > 0)?;
        enough(cut, have)
    }

    /// Палка на факел и на сколько её хватит: своя из-за пояса или из запаса. Нет ни одной — берут головню из костра.
    /// Начатая палка годится, если её хватит туда и обратно. Нет — её бросают в костёр и берут целую.
    pub(crate) fn torch_stick(&mut self, i: usize) -> Option<u32> {
        let far = self.settlers[i].goal.destination().map_or(0, |h| 2 * self.way_back(h));
        if let Some(left) = self.settlers[i].draw_stick() {
            if left == TORCH_TICKS || left > far.max(STUB) {
                return Some(left);
            }
            self.burn_stub(left);
        }
        self.pile_stick(i).then_some(TORCH_TICKS)
    }

    /// Бросить огарок в костёр: сколько в нём осталось, столько огня и даст.
    pub(crate) fn burn_stub(&mut self, left: u32) {
        let fire = self.fire_at();
        self.lamps[fire].feed(Cut::Stick.fire() * left as f32 / TORCH_TICKS as f32);
    }

    /// Взять палку из общей кучи.
    pub(crate) fn pile_stick(&mut self, i: usize) -> bool {
        let pile = &mut self.yard.woodpile[Cut::Stick as usize];
        self.settlers[i].choose(pile, 1, false).iter().sum::<u32>() > 0
    }

    /// Взять дерево из общей кучи.
    pub(crate) fn take_logs(&mut self, i: usize, cut: Cut, n: u32, for_fire: bool) {
        let logs = self.settlers[i].choose(&mut self.yard.woodpile[cut as usize], n, for_fire);
        self.settlers[i].logs = logs;
    }

    pub(crate) fn spend_logs(&mut self, i: usize, n: u32, for_fire: bool) -> Logs {
        let mut held = self.settlers[i].logs;
        let spent = self.settlers[i].choose(&mut held, n, for_fire);
        self.settlers[i].logs = held;
        spent
    }

    /// Сложить дерево в общую кучу по породам.
    pub(crate) fn pile_up(&mut self, cut: Cut, logs: Logs) {
        for (pile, n) in self.yard.woodpile[cut as usize].iter_mut().zip(logs) {
            *pile += n;
        }
    }

    /// Бросить поленья в огонь одно за другим, пока есть куда. Возвращает, сколько
    /// ушло и сколько это дало огня.
    pub(crate) fn kindle(&mut self, i: usize, cut: Cut, n: u32, space: f32) -> (u32, f32) {
        // Кто видит, как дрова занимаются, тому объяснять уже не нужно.
        self.witness(i, Truth::Burns(Fuel::Wood));
        let (mut used, mut fire) = (0, 0.0);
        while used < n && (used == 0 || fire + 0.5 * cut.fire() <= space) {
            let logs = self.spend_logs(i, 1, true);
            let breed = Breed::all().into_iter().find(|b| logs[b.index()] > 0).unwrap_or(Breed::all()[0]);
            let heat = self.heats[breed.index()];
            let unheard = self.settlers.iter().all(|s| s.ember(breed).is_none());
            fire += heat.0 * cut.fire();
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

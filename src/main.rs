mod assets;
mod enemy;
mod frog_lane;
mod hub;
mod lesson_plans;
mod lesson_plans_gen;
mod levels;
mod math_pong;
mod meteor_catch;
mod number_rain;
mod overlay;
mod plasma_breaker;
mod platform;
mod player;
mod progress;
mod question;
mod random;
mod reading_snake;
mod route;
mod screen;
mod theme;
mod ui;

use enemy::{question_uses_visual_count, EnemyGrid, Explosion};
use frog_lane::{FrogLane, FrogLaneAction};
use hub::HubAction;
use levels::Grade;
use macroquad::prelude::*;
use math_pong::{MathPong, MathPongAction};
use meteor_catch::{MeteorCatch, MeteorCatchAction};
use number_rain::{NumberRain, NumberRainAction};
use plasma_breaker::{PlasmaAction, PlasmaBreaker};
use platform::{ActivePlatformBridge, GameEvent, GameOverReason, LifeLossReason, PlatformBridge};
use player::{Bullet, EnemyBullet, Player};
use progress::{AcademyGame, PlayerProgress};
use question::{generate_question, Question};
use reading_snake::{custom_words_from_input, ReadingSnake, ReadingSnakeAction};
use route::StartupRoute;
use screen::{
    enter_fullscreen, primary_pointer_position, primary_tap_position, use_virtual_screen,
    window_conf,
};

// JS bridge for site-exit button visibility (desktop "Back to Home" button).
// `wasm_import_module = "env"` is required since Rust 1.96: undefined symbols
// are now linker errors unless explicitly declared as wasm imports.
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn boohw_starcrusher_set_site_exit_visible(visible: bool);
}

const MAX_GATE_ANSWER_LEN: usize = 8;
const MAX_SPELLING_INPUT_CHARS: usize = 2_000;

#[cfg(target_arch = "wasm32")]
fn set_site_exit_visible(visible: bool) {
    unsafe { boohw_starcrusher_set_site_exit_visible(visible) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameMode {
    /// Star Academy hub — grade badge, star meter, game cards.
    StarAcademyHub,
    /// Full-screen grade picker overlay drawn on top of the hub.
    StarAcademyGradePicker,
    /// Grade-up ceremony overlay — offered when the star meter fills.
    GradeUpCeremony,
    /// Star Academy game #1: Meteor Catch (drag shield to catch correct answer).
    MeteorCatch,
    /// Star Academy game #2: Number Rain (tap the correct falling number).
    NumberRain,
    /// Star Academy game #3: Plasma Breaker (bounce ball to break correct block).
    PlasmaBreaker,
    /// Star Academy game #4: Frog Lane (hop across lanes, count crossings).
    FrogLane,
    Title,
    Playing,
    GateIntro,
    GateQuestion,
    GameOver,
    Victory,
    ReadingSnake,
    SpellingList,
    MathPong,
    AdventureIntro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdventureStep {
    MathInvaders1,
    ReadingSnake,
    MathInvaders2,
    MathPong,
    MathInvaders3,
    NightmareSnake,
    MathInvadersFinal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleMenuPage {
    Main,
    MiniGames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleMenuOption {
    StartAdventure,
    PlayMiniGames,
    MathInvaders,
    MathPong,
    ReadingSnake,
    NightmareSnake,
    SpellingList,
}

impl TitleMenuOption {
    const MAIN: [Self; 3] = [
        Self::StartAdventure,
        Self::PlayMiniGames,
        Self::SpellingList,
    ];
    const MINI_GAMES: [Self; 3] = [Self::ReadingSnake, Self::MathPong, Self::NightmareSnake];

    fn menu_len(page: TitleMenuPage) -> usize {
        match page {
            TitleMenuPage::Main => Self::MAIN.len(),
            TitleMenuPage::MiniGames => Self::MINI_GAMES.len(),
        }
    }

    fn from_index(page: TitleMenuPage, index: usize) -> Self {
        match page {
            TitleMenuPage::Main => Self::MAIN[index % Self::MAIN.len()],
            TitleMenuPage::MiniGames => Self::MINI_GAMES[index % Self::MINI_GAMES.len()],
        }
    }
}

struct Game {
    mode: GameMode,
    /// Persistent player progress — grade, stars, best ratings.
    progress: PlayerProgress,
    title_menu_page: TitleMenuPage,
    title_selection: usize,
    grade: Grade,
    wave: usize,
    score: u32,
    lives: u8,
    player: Player,
    enemies: EnemyGrid,
    player_bullets: Vec<Bullet>,
    enemy_bullets: Vec<EnemyBullet>,
    explosions: Vec<Explosion>,
    active_question: Question,
    gate_question: Question,
    gate_answer: String,
    gate_feedback: Option<(bool, f64)>,
    spelling_input: String,
    gates_remaining: usize,
    last_enemy_fire: f64,
    reading_snake: ReadingSnake,
    math_pong: MathPong,
    meteor_catch: MeteorCatch,
    number_rain: NumberRain,
    plasma_breaker: PlasmaBreaker,
    frog_lane: FrogLane,
    intro_page: usize,
    adventure_active: bool,
    adventure_step: AdventureStep,
    platform: ActivePlatformBridge,
}

impl Game {
    fn new() -> Self {
        // Restore saved grade so returning players continue where they left off.
        let progress = PlayerProgress::load();
        let grade = progress.grade();
        let active_question = generate_question(grade);
        let enemies = EnemyGrid::new(
            grade,
            &grade.config(),
            screen::screen_w(),
            Some(&active_question),
        );

        // Route based on the URL hash (WASM) or CLI flag (native).
        // On WASM, portrait mode defaults to the Star Academy hub; landscape
        // falls back to the legacy title screen so the hub layout isn't clipped.
        let startup_route = StartupRoute::from_platform();
        let (mode, title_menu_page, adventure_active, adventure_step, intro_page) =
            match startup_route {
                StartupRoute::Adventure => (
                    GameMode::AdventureIntro,
                    TitleMenuPage::Main,
                    true,
                    AdventureStep::MathInvaders1,
                    0,
                ),
                StartupRoute::MissionSelect => (
                    GameMode::Title,
                    TitleMenuPage::MiniGames,
                    false,
                    AdventureStep::MathInvaders1,
                    0,
                ),
                StartupRoute::Title => {
                    // On WASM in portrait mode the hub is the home screen.
                    #[cfg(target_arch = "wasm32")]
                    let default_mode = if screen::portrait_layout() {
                        GameMode::StarAcademyHub
                    } else {
                        GameMode::Title
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    let default_mode = GameMode::Title;
                    (
                        default_mode,
                        TitleMenuPage::Main,
                        false,
                        AdventureStep::MathInvaders1,
                        0,
                    )
                }
            };

        Self {
            mode,
            progress,
            title_menu_page,
            title_selection: 0,
            grade,
            wave: 1,
            score: 0,
            lives: 5,
            player: Player::new(screen::screen_w()),
            enemies,
            player_bullets: Vec::new(),
            enemy_bullets: Vec::new(),
            explosions: Vec::new(),
            active_question,
            gate_question: generate_question(grade),
            gate_answer: String::new(),
            gate_feedback: None,
            spelling_input: String::new(),
            gates_remaining: grade.config().question_gate_count,
            last_enemy_fire: 0.0,
            reading_snake: ReadingSnake::new(),
            math_pong: MathPong::new(),
            meteor_catch: MeteorCatch::new(grade),
            number_rain: NumberRain::new(grade),
            plasma_breaker: PlasmaBreaker::new(grade),
            frog_lane: FrogLane::new(grade),
            intro_page,
            adventure_active,
            adventure_step,
            platform: ActivePlatformBridge::default(),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
        self.start_game();
    }

    fn start_game(&mut self) {
        self.mode = GameMode::Playing;
        self.spawn_wave();
    }

    fn launch_title_option(&mut self, option: TitleMenuOption) {
        match option {
            TitleMenuOption::StartAdventure => self.start_adventure(),
            TitleMenuOption::PlayMiniGames => self.go_to_mission_select(),
            TitleMenuOption::MathInvaders => self.reset(),
            TitleMenuOption::MathPong => self.start_math_orbit(),
            TitleMenuOption::ReadingSnake => self.start_reading_planet(),
            TitleMenuOption::NightmareSnake => self.start_night_planet(),
            TitleMenuOption::SpellingList => self.start_spelling_list(),
        }
    }

    fn spawn_wave(&mut self) {
        self.active_question = generate_question(self.grade);
        self.enemies = EnemyGrid::new(
            self.grade,
            &self.grade.config(),
            screen::screen_w(),
            Some(&self.active_question),
        );
        self.player = Player::new(screen::screen_w());
        self.player_bullets.clear();
        self.enemy_bullets.clear();
        self.explosions.clear();
        self.last_enemy_fire = get_time();
    }

    fn begin_gate(&mut self) {
        self.gates_remaining = self.grade.config().question_gate_count;
        self.next_gate_question();
        self.mode = GameMode::GateIntro;
    }

    fn next_gate_question(&mut self) {
        self.gate_question = generate_question(self.grade);
        self.gate_answer.clear();
        self.gate_feedback = None;
    }

    fn update(&mut self) {
        if self.update_mobile_navigation() {
            return;
        }

        // Portrait mobile HTML overlay HOME buttons dispatch Escape. Canvas back
        // taps are suppressed in that configuration, so these modes must handle it.
        if is_key_pressed(KeyCode::Escape) && mode_handles_overlay_home_escape(self.mode) {
            self.exit_to_title();
            return;
        }

        match self.mode {
            GameMode::StarAcademyHub => self.update_hub(),
            GameMode::StarAcademyGradePicker => self.update_grade_picker(),
            GameMode::GradeUpCeremony => self.update_grade_up_ceremony(),
            GameMode::MeteorCatch => self.update_meteor_catch(),
            GameMode::NumberRain => self.update_number_rain(),
            GameMode::PlasmaBreaker => self.update_plasma_breaker(),
            GameMode::FrogLane => self.update_frog_lane(),
            GameMode::Title => {
                let menu_len = TitleMenuOption::menu_len(self.title_menu_page);
                // On portrait mobile the HTML overlay buttons dispatch keyboard
                // events handled below; skip the canvas hit-test to avoid
                // double-firing when a touch also reaches the canvas.
                if !ui::mobile_html_overlay_controls() {
                    if let Some(tap) = primary_tap_position() {
                        if let Some(index) = title_menu_index_at(tap, menu_len) {
                            self.title_selection = index;
                            self.launch_title_option(TitleMenuOption::from_index(
                                self.title_menu_page,
                                self.title_selection,
                            ));
                            return;
                        }
                    }
                }

                if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
                    self.title_selection = (self.title_selection + menu_len - 1) % menu_len;
                } else if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
                    self.title_selection = (self.title_selection + 1) % menu_len;
                }

                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                    self.launch_title_option(TitleMenuOption::from_index(
                        self.title_menu_page,
                        self.title_selection,
                    ));
                } else if is_key_pressed(KeyCode::Escape)
                    && self.title_menu_page == TitleMenuPage::MiniGames
                {
                    self.back_to_main_menu();
                } else if is_key_pressed(KeyCode::M) {
                    self.launch_title_option(TitleMenuOption::MathInvaders);
                } else if is_key_pressed(KeyCode::R) {
                    self.launch_title_option(TitleMenuOption::ReadingSnake);
                } else if is_key_pressed(KeyCode::N) {
                    self.launch_title_option(TitleMenuOption::NightmareSnake);
                } else if is_key_pressed(KeyCode::L) {
                    self.launch_title_option(TitleMenuOption::SpellingList);
                } else if is_key_pressed(KeyCode::P) {
                    if self.title_menu_page == TitleMenuPage::Main {
                        self.launch_title_option(TitleMenuOption::PlayMiniGames);
                    } else {
                        self.launch_title_option(TitleMenuOption::MathPong);
                    }
                }
            }
            GameMode::Playing => self.update_playing(),
            GameMode::GateIntro => {
                let mobile_start = !ui::mobile_html_overlay_controls()
                    && primary_tap_position().is_some_and(ui::mobile_action_button_contains);
                let desktop_start = !screen::portrait_layout() && primary_tap_position().is_some();
                if is_key_pressed(KeyCode::Enter)
                    || is_key_pressed(KeyCode::Space)
                    || mobile_start
                    || desktop_start
                {
                    self.mode = GameMode::GateQuestion;
                }
            }
            GameMode::GateQuestion => self.update_gate_question(),
            GameMode::GameOver | GameMode::Victory => {
                let mobile_start = !ui::mobile_html_overlay_controls()
                    && primary_tap_position().is_some_and(ui::mobile_action_button_contains);
                let desktop_start = !screen::portrait_layout() && primary_tap_position().is_some();
                if is_key_pressed(KeyCode::Enter) || mobile_start || desktop_start {
                    self.reset();
                }
            }
            GameMode::ReadingSnake => match self.reading_snake.update() {
                ReadingSnakeAction::None => {}
                ReadingSnakeAction::ExitToTitle => self.exit_to_title(),
                ReadingSnakeAction::ExitToHub => self.exit_to_hub(),
                ReadingSnakeAction::Completed => self.complete_reading_snake(),
                ReadingSnakeAction::AcademyCompleted { stars } => {
                    self.finish_academy_game(AcademyGame::ReadingSnake, stars);
                }
            },
            GameMode::SpellingList => self.update_spelling_list(),
            GameMode::MathPong => match self.math_pong.update() {
                MathPongAction::None => {}
                MathPongAction::ExitToTitle => self.exit_to_title(),
                MathPongAction::Completed => self.complete_math_pong(),
            },
            GameMode::AdventureIntro => self.update_adventure_intro(),
        }
    }

    fn update_mobile_navigation(&mut self) -> bool {
        // On portrait mobile the HTML overlay HOME button handles back/escape.
        if ui::mobile_html_overlay_controls() {
            return false;
        }

        if !self.should_show_mobile_back_button() {
            return false;
        }

        let Some(tap) = primary_tap_position() else {
            return false;
        };

        if !ui::mobile_back_button_contains(tap) {
            return false;
        }

        match self.mode {
            GameMode::Title if self.title_menu_page == TitleMenuPage::MiniGames => {
                self.back_to_main_menu();
                true
            }
            GameMode::Title => false,
            _ => {
                self.exit_to_title();
                true
            }
        }
    }

    fn should_show_mobile_back_button(&self) -> bool {
        match self.mode {
            // Hub is the top-level screen — no back button needed.
            // Star Academy games draw their own HOME button on canvas.
            GameMode::StarAcademyHub
            | GameMode::StarAcademyGradePicker
            | GameMode::GradeUpCeremony
            | GameMode::MeteorCatch
            | GameMode::NumberRain
            | GameMode::PlasmaBreaker
            | GameMode::FrogLane => false,
            GameMode::Title if self.title_menu_page == TitleMenuPage::MiniGames => true,
            GameMode::Title | GameMode::Playing => false,
            _ => true,
        }
    }

    fn update_playing(&mut self) {
        // HOME overlay button dispatches Escape on portrait mobile.
        if is_key_pressed(KeyCode::Escape) {
            self.exit_to_title();
            return;
        }

        self.player.update(screen::screen_w());

        let touch_fire = self.update_touch_player();
        if (is_key_pressed(KeyCode::Space) || touch_fire) && self.player_bullets.len() < 3 {
            self.player_bullets
                .push(Bullet::new(self.player.center_x(), self.player.top_y()));
        }

        if self.enemies.update() {
            self.platform.emit(&GameEvent::GameOver {
                grade: self.grade,
                wave: self.wave,
                score: self.score,
                reason: GameOverReason::EnemiesReachedBottom,
            });
            self.mode = GameMode::GameOver;
            return;
        }

        self.update_enemy_fire();
        self.update_player_bullets();
        self.update_enemy_bullets();
        self.explosions.retain_mut(|explosion| !explosion.update());

        if self.enemies.is_cleared() {
            let points_awarded = 100 * (self.grade.index() as u32 + 1);
            self.score += points_awarded;
            self.platform.emit(&GameEvent::WaveCleared {
                grade: self.grade,
                wave: self.wave,
                score: self.score,
                points_awarded,
            });
            if self.adventure_active {
                match self.adventure_step {
                    AdventureStep::MathInvaders1 => self.enter_adventure_reading_planet(),
                    AdventureStep::MathInvaders2 => {
                        self.adventure_step = AdventureStep::MathPong;
                        self.start_math_orbit();
                    }
                    AdventureStep::MathInvaders3 => self.enter_adventure_night_planet(),
                    AdventureStep::MathInvadersFinal => {
                        self.begin_gate();
                    }
                    // ReadingSnake / MathPong / NightmareSnake steps are always
                    // paired with GameMode::ReadingSnake or GameMode::MathPong,
                    // never GameMode::Playing, so update_playing cannot reach them.
                    AdventureStep::ReadingSnake
                    | AdventureStep::MathPong
                    | AdventureStep::NightmareSnake => {
                        unreachable!(
                            "non-MathInvaders adventure steps are not active in Playing mode"
                        )
                    }
                }
            } else {
                self.begin_gate();
            }
        }
    }

    fn exit_to_title(&mut self) {
        self.adventure_active = false;
        self.adventure_step = AdventureStep::MathInvaders1;
        // On WASM we go back to the Star Academy hub rather than the legacy
        // title screen.  On native the old title screen is preserved.
        #[cfg(target_arch = "wasm32")]
        {
            self.mode = GameMode::StarAcademyHub;
            set_site_exit_visible(false);
            return;
        }
        // Native: reload back to the HTML landing (or stay on the canvas title).
        #[cfg(not(target_arch = "wasm32"))]
        {
            platform::return_to_landing();
            self.title_menu_page = TitleMenuPage::Main;
            self.mode = GameMode::Title;
        }
    }

    /// Navigate back to the Star Academy hub from any in-game screen.
    fn exit_to_hub(&mut self) {
        self.adventure_active = false;
        self.adventure_step = AdventureStep::MathInvaders1;
        self.mode = GameMode::StarAcademyHub;
    }

    // ── Hub & grade picker ────────────────────────────────────────────────────

    fn update_hub(&mut self) {
        // Keyboard escape for desktop testing
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::G) {
            self.mode = GameMode::StarAcademyGradePicker;
            return;
        }

        match hub::update(&self.progress) {
            HubAction::None => {}
            HubAction::OpenGradePicker => {
                self.mode = GameMode::StarAcademyGradePicker;
            }
            HubAction::LaunchGame(game) => {
                #[cfg(target_arch = "wasm32")]
                set_site_exit_visible(true);
                self.launch_academy_game(game);
            }
        }
    }

    /// Route an academy game completion: award stars, then either offer the
    /// grade-up ceremony (meter just filled and a next grade exists) or
    /// return straight to the hub.
    fn finish_academy_game(&mut self, game: AcademyGame, stars: u8) {
        self.progress.record_best(game, stars);
        let meter_full = self.progress.add_stars(stars);
        self.progress.save();
        if meter_full && self.progress.grade().next().is_some() {
            self.mode = GameMode::GradeUpCeremony;
        } else {
            self.exit_to_hub();
        }
    }

    fn update_grade_up_ceremony(&mut self) {
        // Escape dismisses the offer (the ceremony is offered, never forced).
        if is_key_pressed(KeyCode::Escape) {
            self.exit_to_hub();
            return;
        }

        let Some(tap) = screen::primary_tap_position() else {
            return;
        };

        match hub::ceremony_tap(tap) {
            Some(hub::CeremonyChoice::Advance) => {
                if let Some(next) = self.progress.grade().next() {
                    // Reset the old grade's meter, then advance and persist.
                    self.progress.clear_stars_for_current_grade();
                    self.progress.set_grade(next);
                    self.grade = next;
                }
                self.exit_to_hub();
            }
            // Tap on STAY or anywhere else dismisses; the full meter stays
            // and the ceremony is re-offered after the next game.
            Some(hub::CeremonyChoice::Stay) | None => self.exit_to_hub(),
        }
    }

    fn update_grade_picker(&mut self) {
        // Keyboard: Escape closes picker, number keys select grade
        if is_key_pressed(KeyCode::Escape) {
            self.mode = GameMode::StarAcademyHub;
            return;
        }

        let Some(tap) = screen::primary_tap_position() else {
            return;
        };

        if let Some(grade) = hub::grade_picker_tap(tap) {
            self.progress.set_grade(grade);
            self.grade = grade;
            self.mode = GameMode::StarAcademyHub;
        } else {
            // Tap outside any button dismisses the picker
            self.mode = GameMode::StarAcademyHub;
        }
    }

    /// Launch a Star Academy game from the hub.  Each arm constructs a fresh
    /// game-state struct seeded with the current grade and switches mode.
    fn launch_academy_game(&mut self, game: AcademyGame) {
        match game {
            AcademyGame::MeteorCatch => {
                self.meteor_catch = MeteorCatch::new(self.progress.grade());
                self.mode = GameMode::MeteorCatch;
            }
            AcademyGame::NumberRain => {
                self.number_rain = NumberRain::new(self.progress.grade());
                self.mode = GameMode::NumberRain;
            }
            AcademyGame::PlasmaBreaker => {
                self.plasma_breaker = PlasmaBreaker::new(self.progress.grade());
                self.mode = GameMode::PlasmaBreaker;
            }
            AcademyGame::FrogLane => {
                self.frog_lane = FrogLane::new(self.progress.grade());
                self.mode = GameMode::FrogLane;
            }
            AcademyGame::ReadingSnake => {
                self.reading_snake = ReadingSnake::new_academy(self.progress.grade());
                self.mode = GameMode::ReadingSnake;
            }
        }
    }

    fn update_frog_lane(&mut self) {
        match self.frog_lane.update() {
            FrogLaneAction::None => {}
            FrogLaneAction::ExitToHub => self.exit_to_hub(),
            FrogLaneAction::Completed { stars } => {
                self.finish_academy_game(AcademyGame::FrogLane, stars);
            }
        }
    }

    fn update_plasma_breaker(&mut self) {
        match self.plasma_breaker.update() {
            PlasmaAction::None => {}
            PlasmaAction::ExitToHub => self.exit_to_hub(),
            PlasmaAction::Completed { stars } => {
                self.finish_academy_game(AcademyGame::PlasmaBreaker, stars);
            }
        }
    }

    fn update_number_rain(&mut self) {
        match self.number_rain.update() {
            NumberRainAction::None => {}
            NumberRainAction::ExitToHub => self.exit_to_hub(),
            NumberRainAction::Completed { stars } => {
                self.finish_academy_game(AcademyGame::NumberRain, stars);
            }
        }
    }

    fn update_meteor_catch(&mut self) {
        match self.meteor_catch.update() {
            MeteorCatchAction::None => {}
            MeteorCatchAction::ExitToHub => self.exit_to_hub(),
            MeteorCatchAction::Completed { stars } => {
                self.finish_academy_game(AcademyGame::MeteorCatch, stars);
            }
        }
    }

    fn back_to_main_menu(&mut self) {
        self.title_menu_page = TitleMenuPage::Main;
        self.title_selection = 1;
    }

    fn go_to_mission_select(&mut self) {
        self.title_menu_page = TitleMenuPage::MiniGames;
        self.title_selection = 0;
    }

    fn start_adventure(&mut self) {
        self.intro_page = 0;
        self.adventure_active = true;
        self.adventure_step = AdventureStep::MathInvaders1;
        self.mode = GameMode::AdventureIntro;
    }

    fn start_reading_planet(&mut self) {
        self.reading_snake = ReadingSnake::new();
        self.mode = GameMode::ReadingSnake;
    }

    fn start_math_orbit(&mut self) {
        self.math_pong = MathPong::new();
        self.mode = GameMode::MathPong;
    }

    fn start_night_planet(&mut self) {
        self.reading_snake = ReadingSnake::new_nightmare();
        self.mode = GameMode::ReadingSnake;
    }

    fn start_spelling_list(&mut self) {
        self.spelling_input.clear();
        self.mode = GameMode::SpellingList;
    }

    fn enter_adventure_reading_planet(&mut self) {
        self.adventure_step = AdventureStep::ReadingSnake;
        self.reading_snake = ReadingSnake::new_adventure();
        self.mode = GameMode::ReadingSnake;
    }

    fn enter_adventure_night_planet(&mut self) {
        self.adventure_step = AdventureStep::NightmareSnake;
        self.reading_snake = ReadingSnake::new_adventure_nightmare();
        self.mode = GameMode::ReadingSnake;
    }

    fn complete_reading_snake(&mut self) {
        let nightmare_mode =
            self.adventure_active && self.adventure_step == AdventureStep::NightmareSnake;
        self.platform.emit(&GameEvent::ReadingSnakeComplete {
            adventure_active: self.adventure_active,
            nightmare_mode,
        });

        if !self.adventure_active {
            return;
        }

        match self.adventure_step {
            AdventureStep::ReadingSnake => {
                self.adventure_step = AdventureStep::MathInvaders2;
                self.begin_gate();
            }
            AdventureStep::NightmareSnake => {
                self.adventure_step = AdventureStep::MathInvadersFinal;
                self.begin_gate();
            }
            // MathInvaders* and MathPong steps are paired with GameMode::Playing
            // or GameMode::MathPong, never GameMode::ReadingSnake, so
            // complete_reading_snake cannot be called while they are active.
            AdventureStep::MathInvaders1
            | AdventureStep::MathInvaders2
            | AdventureStep::MathInvaders3
            | AdventureStep::MathInvadersFinal
            | AdventureStep::MathPong => {
                unreachable!("MathInvaders/MathPong steps are not active in ReadingSnake mode")
            }
        }
    }

    fn complete_math_pong(&mut self) {
        self.platform.emit(&GameEvent::MathPongComplete {
            adventure_active: self.adventure_active,
        });

        if !self.adventure_active || self.adventure_step != AdventureStep::MathPong {
            return;
        }

        self.adventure_step = AdventureStep::MathInvaders3;
        self.begin_gate();
    }

    fn update_enemy_fire(&mut self) {
        let interval = self.enemies.fire_interval_ms as f64 / 1000.0;
        if get_time() - self.last_enemy_fire >= interval {
            if let Some((_, enemy)) = self.enemies.random_alive_enemy() {
                self.enemy_bullets
                    .push(EnemyBullet::new(enemy.center_x(), enemy.bottom_y()));
            }
            self.last_enemy_fire = get_time();
        }
    }

    fn update_player_bullets(&mut self) {
        let mut next_bullets = Vec::new();
        for mut bullet in self.player_bullets.drain(..) {
            if bullet.update() {
                continue;
            }

            if let Some((enemy_idx, is_correct)) = self.enemies.check_bullet_hit(
                bullet.x,
                bullet.y,
                Some(self.active_question.correct_answer),
            ) {
                let enemy = &self.enemies.enemies[enemy_idx];
                self.explosions
                    .push(Explosion::new(enemy.center_x(), enemy.bottom_y()));

                if is_correct {
                    if question_uses_visual_count(&self.active_question) {
                        self.enemies.clear_all();
                    } else {
                        self.enemies.kill_enemy(enemy_idx);
                    }
                    let points_awarded = 10 + self.grade.index() as u32 * 5;
                    self.score += points_awarded;
                    self.platform.emit(&GameEvent::CorrectMathInvadersHit {
                        grade: self.grade,
                        score: self.score,
                        points_awarded,
                    });
                    if !self.enemies.is_cleared() {
                        self.active_question = generate_question(self.grade);
                        self.enemies.assign_answers(&self.active_question);
                    }
                } else {
                    self.lives = self.lives.saturating_sub(1);
                    self.platform.emit(&GameEvent::LifeLost {
                        grade: self.grade,
                        lives_remaining: self.lives,
                        reason: LifeLossReason::WrongTarget,
                    });
                }
            } else {
                next_bullets.push(bullet);
            }
        }
        self.player_bullets = next_bullets;
    }

    fn update_enemy_bullets(&mut self) {
        let mut next_bullets = Vec::new();
        for mut bullet in self.enemy_bullets.drain(..) {
            if bullet.update() {
                continue;
            }

            if self.player.contains_point(bullet.x, bullet.y) {
                self.explosions.push(Explosion::new(bullet.x, bullet.y));
                self.lives = self.lives.saturating_sub(1);
                self.platform.emit(&GameEvent::LifeLost {
                    grade: self.grade,
                    lives_remaining: self.lives,
                    reason: LifeLossReason::EnemyHit,
                });
            } else {
                next_bullets.push(bullet);
            }
        }
        self.enemy_bullets = next_bullets;

        if self.lives == 0 {
            self.platform.emit(&GameEvent::GameOver {
                grade: self.grade,
                wave: self.wave,
                score: self.score,
                reason: GameOverReason::LivesExhausted,
            });
            self.mode = GameMode::GameOver;
        }
    }

    fn update_gate_question(&mut self) {
        let mut submit_answer = false;

        // Digit input via is_key_pressed so that synthetic keydown events fired
        // by the HTML overlay keypad are handled correctly.  get_char_pressed()
        // only fires on real keypress events and is therefore unreachable from
        // the overlay buttons.
        const DIGIT_KEYS: [(KeyCode, char); 10] = [
            (KeyCode::Key0, '0'),
            (KeyCode::Key1, '1'),
            (KeyCode::Key2, '2'),
            (KeyCode::Key3, '3'),
            (KeyCode::Key4, '4'),
            (KeyCode::Key5, '5'),
            (KeyCode::Key6, '6'),
            (KeyCode::Key7, '7'),
            (KeyCode::Key8, '8'),
            (KeyCode::Key9, '9'),
        ];
        for (key, ch) in DIGIT_KEYS {
            if is_key_pressed(key) && self.gate_answer.len() < MAX_GATE_ANSWER_LEN {
                self.gate_answer.push(ch);
            }
        }

        // Minus sign: hardware keyboard only — no overlay button for it.
        while let Some(ch) = get_char_pressed() {
            if ch == '-' && self.gate_answer.is_empty() {
                self.gate_answer.push(ch);
            }
        }

        if is_key_pressed(KeyCode::Backspace) {
            self.gate_answer.pop();
        }

        // On portrait mobile the HTML keypad buttons deliver input via
        // keydown events (handled above); skip canvas hit-testing to avoid
        // double-firing when a touch propagates through the overlay to the canvas.
        if !ui::mobile_html_overlay_controls() {
            if let Some(tap) = primary_tap_position() {
                match gate_key_at(tap) {
                    Some(GateKey::Digit(digit)) if self.gate_answer.len() < MAX_GATE_ANSWER_LEN => {
                        self.gate_answer.push(digit);
                    }
                    Some(GateKey::Digit(_)) => {}
                    Some(GateKey::Delete) => {
                        self.gate_answer.pop();
                    }
                    Some(GateKey::Submit) => submit_answer = true,
                    None => {}
                }
            }
        }

        if is_key_pressed(KeyCode::Enter) {
            submit_answer = true;
        }

        if submit_answer && !self.gate_answer.is_empty() {
            let answer = self.gate_answer.parse::<i64>().ok();
            let is_correct = answer == Some(self.gate_question.correct_answer);
            self.gate_feedback = Some((is_correct, get_time()));

            if is_correct {
                self.score += 50 * (self.grade.index() as u32 + 1);
                self.gates_remaining = self.gates_remaining.saturating_sub(1);
            }

            self.platform.emit(&GameEvent::GateAnswer {
                grade: self.grade,
                correct: is_correct,
                score: self.score,
                gates_remaining: self.gates_remaining,
            });

            if is_correct {
                if self.gates_remaining == 0 {
                    self.advance_grade_or_finish();
                } else {
                    self.next_gate_question();
                }
            } else {
                self.gate_answer.clear();
            }
        }
    }

    fn update_spelling_list(&mut self) {
        if is_key_pressed(KeyCode::Escape) {
            self.exit_to_title();
            return;
        }

        while let Some(ch) = get_char_pressed() {
            if self.spelling_input.chars().count() < MAX_SPELLING_INPUT_CHARS
                && (ch.is_ascii_alphabetic()
                    || ch == ' '
                    || ch == ','
                    || ch == ':'
                    || ch == ';'
                    || ch == '.'
                    || ch == '\''
                    || ch == '-'
                    || ch == '\n'
                    || ch == '\r')
            {
                self.spelling_input.push(ch);
            }
        }

        if is_key_pressed(KeyCode::Backspace) {
            self.spelling_input.pop();
        }

        let mut start_nightmare = is_key_pressed(KeyCode::N);
        let mut start_reading = is_key_pressed(KeyCode::Enter) || start_nightmare;

        // On portrait mobile the HTML PLAY/NIGHT overlay buttons fire key:n /
        // enter keydown events handled above; suppress the canvas tap path to
        // avoid double-firing.
        if !ui::mobile_html_overlay_controls() {
            if let Some(tap) = primary_tap_position() {
                if ui::spelling_nightmare_button_contains(tap) {
                    start_nightmare = true;
                    start_reading = true;
                } else if ui::spelling_play_button_contains(tap) {
                    start_reading = true;
                }
            }
        }

        if start_reading {
            let custom_words = custom_words_from_input(&self.spelling_input);
            self.reading_snake = if start_nightmare {
                ReadingSnake::new_nightmare_with_words(custom_words)
            } else {
                ReadingSnake::new_with_words(custom_words)
            };
            self.mode = GameMode::ReadingSnake;
        }
    }

    fn update_adventure_intro(&mut self) {
        let total_pages = ui::adventure_intro_page_count();

        let mobile_continue = !ui::mobile_html_overlay_controls()
            && primary_tap_position().is_some_and(ui::mobile_action_button_contains);
        let desktop_continue = !screen::portrait_layout() && primary_tap_position().is_some();

        if is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
            || mobile_continue
            || desktop_continue
        {
            if self.intro_page + 1 >= total_pages {
                self.start_adventure_math_invaders();
            } else {
                self.intro_page += 1;
            }
        } else if is_key_pressed(KeyCode::Escape) {
            self.exit_to_title();
        }
    }

    fn update_touch_player(&mut self) -> bool {
        let ship_w = self.player.effective_width();
        // Portrait: restrict to the lower ~32% of the screen (near the ship at
        // y≈85%) so mid-screen gestures don't accidentally move or fire.
        // Landscape: fixed zone below the enemy field.
        let move_threshold = if screen::portrait_layout() {
            screen::screen_h() * 0.68
        } else {
            520.0
        };
        let fire_threshold = if screen::portrait_layout() {
            screen::screen_h() * 0.63
        } else {
            470.0
        };

        if let Some(pointer) = primary_pointer_position() {
            if pointer.y > move_threshold {
                self.player.x =
                    (pointer.x - ship_w / 2.0).clamp(8.0, screen::screen_w() - ship_w - 8.0);
            }
        }

        if screen::portrait_layout() {
            primary_pointer_position().is_some_and(|pointer| pointer.y > fire_threshold)
        } else {
            primary_tap_position().is_some_and(|tap| tap.y > fire_threshold)
        }
    }

    fn start_adventure_math_invaders(&mut self) {
        let mut next = Self::new();
        next.adventure_active = true;
        next.adventure_step = AdventureStep::MathInvaders1;
        *self = next;
        self.start_game();
    }

    fn advance_grade_or_finish(&mut self) {
        if let Some(next_grade) = self.grade.next() {
            let from_grade = self.grade;
            self.grade = next_grade;
            self.wave += 1;
            self.spawn_wave();
            self.mode = GameMode::Playing;
            self.platform.emit(&GameEvent::GradeAdvanced {
                from_grade,
                to_grade: next_grade,
                wave: self.wave,
                score: self.score,
            });
        } else {
            self.platform
                .emit(&GameEvent::FinalVictory { score: self.score });
            self.mode = GameMode::Victory;
        }
    }

    fn draw(&self) {
        use_virtual_screen();
        clear_background(BLACK);

        match self.mode {
            GameMode::StarAcademyHub => {
                clear_background(theme::BG_TOP);
                draw_starfield();
                hub::draw(&self.progress);
            }
            GameMode::StarAcademyGradePicker => {
                clear_background(theme::BG_TOP);
                draw_starfield();
                hub::draw(&self.progress);
                hub::draw_grade_picker(self.progress.grade());
            }
            GameMode::GradeUpCeremony => {
                clear_background(theme::BG_TOP);
                draw_starfield();
                hub::draw(&self.progress);
                hub::draw_grade_ceremony(self.progress.grade());
            }
            GameMode::MeteorCatch => self.meteor_catch.draw(),
            GameMode::NumberRain => self.number_rain.draw(),
            GameMode::PlasmaBreaker => self.plasma_breaker.draw(),
            GameMode::FrogLane => self.frog_lane.draw(),
            GameMode::Title => ui::draw_title_screen(
                self.title_menu_page == TitleMenuPage::MiniGames,
                self.title_selection,
            ),
            GameMode::Playing => self.draw_playing(),
            GameMode::GateIntro => {
                self.draw_playing();
                ui::draw_question_gate(&self.grade, self.grade.math_topics(), true);
            }
            GameMode::GateQuestion => self.draw_gate_question(),
            GameMode::GameOver => {
                self.draw_playing();
                ui::draw_game_over(self.score, &self.grade);
            }
            GameMode::Victory => ui::draw_victory_screen(self.score),
            GameMode::ReadingSnake => self.reading_snake.draw(),
            GameMode::SpellingList => ui::draw_spelling_list_screen(&self.spelling_input),
            GameMode::MathPong => self.math_pong.draw(),
            GameMode::AdventureIntro => ui::draw_adventure_intro(self.intro_page),
        }

        if self.should_show_mobile_back_button() {
            if self.mode == GameMode::Title && self.title_menu_page == TitleMenuPage::MiniGames {
                ui::draw_mobile_back_button("BACK");
            } else {
                ui::draw_mobile_back_button("HOME");
            }
        }

        self.sync_html_overlay();
    }

    fn sync_html_overlay(&self) {
        if !screen::portrait_layout() {
            overlay::clear();
            return;
        }

        let state = match self.mode {
            // Hub, picker, and Star Academy games are fully canvas-driven —
            // no HTML overlay needed (the HOME button is drawn on the canvas).
            GameMode::StarAcademyHub
            | GameMode::StarAcademyGradePicker
            | GameMode::GradeUpCeremony
            | GameMode::MeteorCatch
            | GameMode::NumberRain
            | GameMode::PlasmaBreaker
            | GameMode::FrogLane => overlay::OverlayState::empty(),
            GameMode::Title => {
                if self.title_menu_page == TitleMenuPage::MiniGames {
                    overlay::OverlayState::empty()
                        .with_home("HOME", "escape")
                        .button("Reading Planet", "key:r", "menu-0")
                        .button("Math Orbit", "key:p", "menu-1")
                        .button("Night Planet", "key:n", "menu-2")
                } else {
                    overlay::OverlayState::empty()
                        .button("Launch Game", "enter", "menu-0")
                        .button("Select Mission", "key:p", "menu-1")
                        .button("Word Cargo", "key:l", "menu-2")
                }
            }
            GameMode::AdventureIntro => {
                let label = if self.intro_page + 1 >= ui::adventure_intro_page_count() {
                    "START"
                } else {
                    "CONTINUE"
                };
                overlay::OverlayState::empty()
                    .with_home("HOME", "escape")
                    .button(label, "enter", "action")
            }
            GameMode::GateIntro => overlay::OverlayState::empty()
                .with_home("HOME", "escape")
                .button("START", "enter", "action"),
            GameMode::GameOver | GameMode::Victory => overlay::OverlayState::empty()
                .with_home("HOME", "escape")
                .button("START", "enter", "action"),
            GameMode::ReadingSnake => {
                let mut state = overlay::OverlayState::empty().with_home("HOME", "escape");
                if let Some((label, slot)) = self.reading_snake.mobile_overlay_action() {
                    state = state.button(label, "enter", slot);
                }
                state
            }
            GameMode::MathPong => {
                let mut state = overlay::OverlayState::empty().with_home("HOME", "escape");
                if let Some(label) = self.math_pong.mobile_overlay_action_label() {
                    state = state.button(label, "enter", "action");
                }
                state
            }
            GameMode::SpellingList => overlay::OverlayState::empty()
                .with_home("HOME", "escape")
                .button("PLAY", "enter", "spelling-play")
                .button("NIGHT", "key:n", "spelling-night"),
            // Playing (Math Invaders) needs a HOME button so mobile players can
            // exit. Escape is handled locally in update_playing().
            GameMode::Playing => overlay::OverlayState::empty().with_home("HOME", "escape"),
            GameMode::GateQuestion => {
                const KEYPAD: [(&str, &str, &str); 12] = [
                    ("1", "key:1", "keypad-0"),
                    ("2", "key:2", "keypad-1"),
                    ("3", "key:3", "keypad-2"),
                    ("4", "key:4", "keypad-3"),
                    ("5", "key:5", "keypad-4"),
                    ("6", "key:6", "keypad-5"),
                    ("7", "key:7", "keypad-6"),
                    ("8", "key:8", "keypad-7"),
                    ("9", "key:9", "keypad-8"),
                    ("DEL", "backspace", "keypad-9"),
                    ("0", "key:0", "keypad-10"),
                    ("OK", "enter", "keypad-11"),
                ];
                let mut state = overlay::OverlayState::empty().with_home("HOME", "escape");
                for (label, action, slot) in KEYPAD {
                    state = state.button(label, action, slot);
                }
                state
            }
        };

        overlay::publish(&state);
    }

    fn draw_playing(&self) {
        draw_starfield();
        assets::draw_border(screen::screen_w(), screen::screen_h());
        self.enemies.draw(self.grade.enemy_color());
        self.player.draw();

        for bullet in &self.player_bullets {
            bullet.draw();
        }
        for bullet in &self.enemy_bullets {
            bullet.draw();
        }
        for explosion in &self.explosions {
            explosion.draw();
        }

        ui::draw_hud(
            &self.grade,
            self.score,
            self.lives,
            self.wave,
            Some(&self.active_question.text),
        );
    }

    fn draw_gate_question(&self) {
        draw_starfield();
        assets::draw_border(screen::screen_w(), screen::screen_h());
        ui::draw_question_gate(&self.grade, self.grade.math_topics(), false);

        let question_lines: Vec<&str> = self.gate_question.text.lines().collect();
        for (i, line) in question_lines.iter().enumerate() {
            let text_size = ui::gate_question_text_size();
            let metrics = measure_text(line, None, text_size, 1.0);
            let question_center_x = ui::gate_question_x() + ui::gate_question_w() / 2.0;
            draw_text(
                line,
                question_center_x - metrics.width / 2.0,
                ui::gate_question_y() + i as f32 * ui::gate_question_line_gap(),
                text_size as f32,
                YELLOW,
            );
        }

        ui::draw_answer_input(&self.gate_answer);
        if let Some((is_correct, _)) = self.gate_feedback {
            ui::draw_answer_feedback(is_correct);
        }
    }
}

enum GateKey {
    Digit(char),
    Delete,
    Submit,
}

fn title_menu_index_at(point: Vec2, menu_len: usize) -> Option<usize> {
    let (row_left, row_right, row_top, row_h, row_gap) = if screen::portrait_layout() {
        (
            ui::MOBILE_TITLE_MENU_X,
            ui::MOBILE_TITLE_MENU_X + ui::MOBILE_TITLE_MENU_W,
            ui::MOBILE_TITLE_MENU_ROW_TOP,
            ui::MOBILE_TITLE_MENU_ROW_H,
            ui::MOBILE_TITLE_MENU_ROW_GAP,
        )
    } else {
        (
            ui::TITLE_MENU_X + 22.0,
            ui::TITLE_MENU_X + ui::TITLE_MENU_W - 22.0,
            ui::TITLE_MENU_ROW_TOP,
            ui::TITLE_MENU_ROW_H,
            ui::TITLE_MENU_ROW_GAP,
        )
    };

    if point.x < row_left || point.x > row_right {
        return None;
    }

    (0..menu_len).find(|index| {
        let row_y = row_top + *index as f32 * (row_h + row_gap);
        point.y >= row_y && point.y <= row_y + row_h
    })
}

/// Modes whose HTML overlay publishes a HOME button with action `"escape"`.
/// Each must route Escape to `exit_to_title` when canvas back taps are off.
fn mode_handles_overlay_home_escape(mode: GameMode) -> bool {
    matches!(
        mode,
        GameMode::GateIntro | GameMode::GateQuestion | GameMode::GameOver | GameMode::Victory
    )
}

fn gate_key_at(point: Vec2) -> Option<GateKey> {
    let labels = [
        GateKey::Digit('1'),
        GateKey::Digit('2'),
        GateKey::Digit('3'),
        GateKey::Digit('4'),
        GateKey::Digit('5'),
        GateKey::Digit('6'),
        GateKey::Digit('7'),
        GateKey::Digit('8'),
        GateKey::Digit('9'),
        GateKey::Delete,
        GateKey::Digit('0'),
        GateKey::Submit,
    ];

    for (index, key) in labels.into_iter().enumerate() {
        if ui::keypad_button_rect(index).contains(point) {
            return Some(key);
        }
    }

    None
}

fn draw_starfield() {
    for i in 0..90 {
        let x = ((i * 73 + 19) % screen::screen_w() as i32) as f32;
        let y = ((i * 41 + 37) % (screen::screen_h() as i32 - 40)) as f32;
        assets::draw_star(x, y, 0.6 + (i % 3) as f32 * 0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::{mode_handles_overlay_home_escape, GameMode};

    #[test]
    fn overlay_home_escape_is_handled_for_gate_and_endgame_modes() {
        for mode in [
            GameMode::GateIntro,
            GameMode::GateQuestion,
            GameMode::GameOver,
            GameMode::Victory,
        ] {
            assert!(
                mode_handles_overlay_home_escape(mode),
                "{mode:?} publishes an overlay HOME button"
            );
        }
    }

    #[test]
    fn overlay_home_escape_is_not_duplicated_for_modes_with_local_handlers() {
        for mode in [
            GameMode::Title,
            GameMode::Playing,
            GameMode::AdventureIntro,
            GameMode::ReadingSnake,
            GameMode::SpellingList,
            GameMode::MathPong,
            GameMode::MeteorCatch,
            GameMode::NumberRain,
            GameMode::PlasmaBreaker,
            GameMode::FrogLane,
            GameMode::GradeUpCeremony,
        ] {
            assert!(
                !mode_handles_overlay_home_escape(mode),
                "{mode:?} should handle Escape in its own update path"
            );
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    enter_fullscreen();
    next_frame().await;
    enter_fullscreen();
    use_virtual_screen();

    let mut game = Game::new();

    loop {
        game.update();
        game.draw();
        next_frame().await;
    }
}

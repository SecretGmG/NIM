//! Playing on the board: human moves, the bot, undo, hints and analysis demand.

use std::collections::HashSet;

use bevy::prelude::*;
use bevy_egui::input::egui_wants_any_keyboard_input;
use taking_game::Position;

use crate::model::{Game, Indexed, MoveError, NodeId, Player, TooManyNodes};
use crate::solver::{Demand, Query, Solver};
use crate::state::{CurrentBoard, Feedback, Mode, Pointer, Selection};

pub struct PlayPlugin;

impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentGame>()
            .init_resource::<PlaySettings>()
            .init_resource::<Current>()
            .add_message::<PlayAction>()
            .add_systems(
                OnEnter(Mode::Play),
                |mut actions: MessageWriter<PlayAction>| {
                    actions.write(PlayAction::NewGame);
                },
            )
            .add_systems(
                Update,
                (
                    (
                        mouse_input,
                        keyboard_input.run_if(not(egui_wants_any_keyboard_input)),
                    ),
                    apply_actions,
                    update_current,
                    bot_play,
                    update_current,
                )
                    .chain()
                    .in_set(PositionSystems)
                    .run_if(in_state(Mode::Play)),
            );
    }
}

/// Finish applying edits or moves before requesting solver work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PositionSystems;

#[derive(Resource, Default, Deref, DerefMut)]
pub struct CurrentGame(pub Game);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opponent {
    Human,
    Bot,
}

#[derive(Resource)]
pub struct PlaySettings {
    pub opponent: Opponent,
    /// The side the bot plays when the opponent is the bot.
    pub bot_player: Player,
    /// Whether the analysis panel is open.
    pub analysis: bool,
    /// Explicit one-position request, independent of hints and move analysis.
    pub nimber_for: Option<Position>,
    /// The position whose winning move is being hinted at.
    pub hint_for: Option<Position>,
    /// Seconds the bot waits before moving, so its moves can be followed.
    pub bot_delay: f32,
}

impl Default for PlaySettings {
    fn default() -> Self {
        Self {
            opponent: Opponent::Bot,
            bot_player: Player::Second,
            analysis: false,
            nimber_for: None,
            hint_for: None,
            bot_delay: 0.6,
        }
    }
}

impl PlaySettings {
    pub fn is_bot(&self, player: Player) -> bool {
        self.opponent == Opponent::Bot && player == self.bot_player
    }

    pub fn name(&self, player: Player) -> &'static str {
        match (self.opponent, player, self.is_bot(player)) {
            (Opponent::Bot, _, true) => "The bot",
            (Opponent::Bot, _, false) => "You",
            (Opponent::Human, Player::First, _) => "Player 1",
            (Opponent::Human, Player::Second, _) => "Player 2",
        }
    }
}

/// The position in play and what the selection would do, kept up to date.
#[derive(Resource, Default)]
pub struct Current {
    /// The live nodes as a solver position, unless there are too many.
    pub indexed: Option<Result<Indexed, TooManyNodes>>,
    /// The position left by taking the selection, or why that is illegal;
    /// `None` without a selection.
    pub after_selection: Option<Result<Position, MoveError>>,
    /// Live, unselected nodes that can extend a nonempty selection.
    pub additions: HashSet<NodeId>,
    /// When the last move was played, in seconds since startup.
    pub last_move_at: f32,
}

impl Current {
    pub fn can_toggle(&self, selection: &Selection, id: NodeId) -> bool {
        selection.nodes.is_empty() || selection.contains(id) || self.additions.contains(&id)
    }

    pub fn position(&self) -> Option<&Indexed> {
        self.indexed.as_ref()?.as_ref().ok()
    }
}

/// Play commands, sent by shortcuts and by the UI.
#[derive(Message, Clone, Debug)]
pub enum PlayAction {
    NewGame,
    Take,
    Select(Vec<NodeId>),
    Undo,
    Redo,
    Hint,
    ToggleAnalysis,
    /// Lets the bot play its smallest move without thinking.
    QuickBotMove,
}

fn is_human_turn(game: &Game, settings: &PlaySettings) -> bool {
    !settings.is_bot(game.to_move())
}

fn mouse_input(
    buttons: Res<ButtonInput<MouseButton>>,
    pointer: Res<Pointer>,
    current: Res<Current>,
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    settings: Res<PlaySettings>,
    mut selection: ResMut<Selection>,
) {
    if !buttons.just_pressed(MouseButton::Left) || pointer.world.is_none() {
        return;
    }
    if !is_human_turn(&game, &settings) || game.winner(&board).is_some() {
        return;
    }
    if let Some(node) = pointer.node {
        if current.can_toggle(&selection, node) {
            selection.toggle(node);
        }
    } else if let Some(line) = pointer.line {
        // Clicking a line selects all of its remaining nodes.
        selection.nodes = board.lines()[line]
            .nodes()
            .iter()
            .copied()
            .filter(|&id| !game.is_taken(id))
            .collect();
    } else if !selection.is_empty() {
        selection.clear();
    }
}

fn keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut selection: ResMut<Selection>,
    mut actions: MessageWriter<PlayAction>,
) {
    let pressed = |key| keys.just_pressed(key);
    let ctrl = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if ctrl {
        if pressed(KeyCode::KeyZ) {
            actions.write(if shift {
                PlayAction::Redo
            } else {
                PlayAction::Undo
            });
        } else if pressed(KeyCode::KeyY) {
            actions.write(PlayAction::Redo);
        }
        return;
    }
    if pressed(KeyCode::Enter) || pressed(KeyCode::NumpadEnter) || pressed(KeyCode::Space) {
        actions.write(PlayAction::Take);
    }
    if pressed(KeyCode::Escape) && !selection.is_empty() {
        selection.clear();
    }
    if pressed(KeyCode::KeyH) {
        actions.write(PlayAction::Hint);
    }
    if pressed(KeyCode::KeyA) {
        actions.write(PlayAction::ToggleAnalysis);
    }
    if pressed(KeyCode::KeyN) {
        actions.write(PlayAction::NewGame);
    }
}

fn apply_actions(
    mut actions: MessageReader<PlayAction>,
    board: Res<CurrentBoard>,
    mut game: ResMut<CurrentGame>,
    mut settings: ResMut<PlaySettings>,
    mut selection: ResMut<Selection>,
    mut feedback: ResMut<Feedback>,
    mut current: ResMut<Current>,
    time: Res<Time>,
) {
    for action in actions.read() {
        match action {
            PlayAction::NewGame => {
                settings.hint_for = None;
                game.0 = Game::default();
                selection.clear();
                current.last_move_at = time.elapsed_secs();
                if board.is_empty() {
                    feedback.info(
                        &time,
                        "The board is empty: draw something in the editor first",
                    );
                }
            }
            PlayAction::Take => {
                if game.winner(&board).is_some() {
                    feedback.info(&time, "The game is over");
                } else if !is_human_turn(&game, &settings) {
                    feedback.info(&time, "Wait for the bot to move");
                } else {
                    match game.play(&board, &selection.nodes) {
                        Ok(()) => {
                            selection.clear();
                            current.last_move_at = time.elapsed_secs();
                        }
                        Err(error) => feedback.error(
                            &time,
                            format!("Illegal move: {error}"),
                            selection.nodes.clone(),
                        ),
                    }
                }
            }
            PlayAction::Select(nodes) => {
                if is_human_turn(&game, &settings)
                    && board.check_move(nodes, |id| !game.is_taken(id)).is_ok()
                {
                    selection.nodes.clone_from(nodes);
                }
            }
            PlayAction::Undo | PlayAction::Redo => {
                let undo = matches!(action, PlayAction::Undo);
                let step = |game: &mut Game| if undo { game.undo() } else { game.redo() };
                if !step(&mut game) {
                    feedback.info(
                        &time,
                        if undo {
                            "Nothing to undo"
                        } else {
                            "Nothing to redo"
                        },
                    );
                    continue;
                }
                // Against the bot, step back (or forward) to a human turn.
                while !is_human_turn(&game, &settings)
                    && game.winner(&board).is_none()
                    && step(&mut game)
                {}
                selection.clear();
                current.last_move_at = time.elapsed_secs();
            }
            PlayAction::Hint => match current.position() {
                Some(indexed) => {
                    let position = indexed.position.clone();
                    settings.hint_for = if settings.hint_for.as_ref() == Some(&position) {
                        None
                    } else {
                        Some(position)
                    };
                }
                None => feedback.error(&time, "The solver cannot handle this board", Vec::new()),
            },
            PlayAction::ToggleAnalysis => settings.analysis = !settings.analysis,
            PlayAction::QuickBotMove => {
                if let Some(take) = quick_move(&board, &game) {
                    game.play(&board, &take)
                        .expect("a single live node is a legal move");
                    selection.clear();
                    current.last_move_at = time.elapsed_secs();
                }
            }
        }
    }
}

/// The smallest move: a single live node.
fn quick_move(board: &CurrentBoard, game: &Game) -> Option<Vec<NodeId>> {
    let node = board.nodes().iter().find(|node| !game.is_taken(node.id))?;
    Some(vec![node.id])
}

fn update_current(
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    selection: Res<Selection>,
    mut current: ResMut<Current>,
) {
    let board_changed = board.is_changed() || game.is_changed() || current.indexed.is_none();
    if !board_changed && !selection.is_changed() {
        return;
    }
    let live = |id| !game.is_taken(id);
    if board_changed {
        current.indexed = Some(board.indexed(live));
    }
    current.additions.clear();
    if !selection.nodes.is_empty() {
        current.additions.extend(
            board
                .lines_covering(&selection.nodes)
                .flat_map(|line| line.nodes().iter().copied())
                .filter(|&id| live(id) && !selection.contains(id)),
        );
    }
    current.after_selection = if selection.nodes.is_empty() {
        None
    } else {
        match board.check_move(&selection.nodes, live) {
            Err(error) => Some(Err(error)),
            Ok(()) => current.position().map(|indexed| {
                Ok(indexed
                    .position
                    .play(indexed.nodes_of(selection.nodes.iter().copied())))
            }),
        }
    };
}

fn bot_play(
    board: Res<CurrentBoard>,
    mut game: ResMut<CurrentGame>,
    settings: Res<PlaySettings>,
    solver: Res<Solver>,
    mut current: ResMut<Current>,
    mut selection: ResMut<Selection>,
    mut feedback: ResMut<Feedback>,
    time: Res<Time>,
) {
    if is_human_turn(&game, &settings) || game.winner(&board).is_some() || board.is_empty() {
        return;
    }
    if time.elapsed_secs() - current.last_move_at < settings.bot_delay {
        return;
    }
    let take = match &current.indexed {
        Some(Ok(indexed)) => match solver.bot_move(&indexed.position) {
            Some(Some(take)) => indexed.ids_of(take),
            _ => return,
        },
        Some(Err(error)) => {
            feedback.error(
                &time,
                format!("{error}: the bot plays a random-ish move"),
                Vec::new(),
            );
            match quick_move(&board, &game) {
                Some(take) => take,
                None => return,
            }
        }
        None => return,
    };
    match game.play(&board, &take) {
        Ok(()) => {
            selection.clear();
            current.last_move_at = time.elapsed_secs();
        }
        Err(error) => error!("the bot chose an illegal move {take:?}: {error}"),
    }
}

pub fn demand(
    mode: Res<State<Mode>>,
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    mut settings: ResMut<PlaySettings>,
    current: Res<Current>,
    mut demand: ResMut<Demand>,
) {
    let position = current.position().map(|indexed| &indexed.position);
    if settings.nimber_for.as_ref() != position && settings.nimber_for.is_some() {
        settings.nimber_for = None;
    }
    if settings.hint_for.is_some() && settings.hint_for.as_ref() != position {
        settings.hint_for = None;
    }
    let Some(position) = position else { return };
    let playing = *mode.get() == Mode::Play;
    if playing && !is_human_turn(&game, &settings) && game.winner(&board).is_none() {
        demand.push(Query::BotMove(position.clone()));
    }
    if playing && (settings.analysis || settings.hint_for.is_some()) {
        demand.push(Query::Analyse(position.clone()));
    } else if settings.nimber_for.is_some() {
        demand.push(Query::Nimber(position.clone()));
    }
    if playing
        && settings.analysis
        && let Some(Ok(after)) = &current.after_selection
    {
        demand.push(Query::Nimber(after.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Board;

    #[test]
    fn nimber_requests_are_position_specific_and_do_not_reveal_moves() {
        for mode in [Mode::Edit, Mode::Play] {
            let board = crate::presets::Preset::Kayles(8).board();
            let indexed = board.indexed(|_| true).unwrap();
            let position = indexed.position.clone();
            let mut app = App::new();
            app.insert_resource(State::new(mode))
                .insert_resource(CurrentBoard(board))
                .init_resource::<CurrentGame>()
                .init_resource::<PlaySettings>()
                .init_resource::<Demand>()
                .insert_resource(Current {
                    indexed: Some(Ok(indexed)),
                    ..default()
                })
                .add_systems(Update, demand);
            app.update();
            assert!(app.world().resource::<Demand>().0.is_empty());
            app.world_mut().resource_mut::<PlaySettings>().nimber_for = Some(position.clone());
            app.update();
            assert_eq!(
                app.world().resource::<Demand>().0,
                [Query::Nimber(position)]
            );
            let settings = app.world().resource::<PlaySettings>();
            assert!(!settings.analysis && settings.hint_for.is_none());

            app.world_mut().resource_mut::<Demand>().0.clear();
            let changed = Board::default().indexed(|_| true);
            app.world_mut().resource_mut::<Current>().indexed = Some(changed);
            app.update();
            assert!(app.world().resource::<Demand>().0.is_empty());
            assert!(app.world().resource::<PlaySettings>().nimber_for.is_none());
        }
    }

    #[test]
    fn clicks_follow_all_common_lines_and_never_add_an_illegal_node() {
        let mut board = Board::default();
        let [a, b, c, d, e, taken, solo] =
            std::array::from_fn(|i| board.add_node(Vec2::X * i as f32));
        board.add_line([a, b, c, taken]).unwrap();
        board.add_line([a, b, d]).unwrap();
        board.add_line([a, e]).unwrap();
        board.add_line([b, e]).unwrap();
        let mut game = Game::default();
        game.play(&board, &[taken]).unwrap();

        let mut app = App::new();
        app.insert_resource(CurrentBoard(board))
            .insert_resource(CurrentGame(game))
            .insert_resource(PlaySettings {
                opponent: Opponent::Human,
                ..default()
            })
            .init_resource::<Current>()
            .init_resource::<Selection>()
            .init_resource::<Pointer>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, (mouse_input, update_current).chain());
        let mut click = |id, selected: &[NodeId], additions: &[NodeId]| {
            *app.world_mut().resource_mut::<Pointer>() = Pointer {
                node: Some(id),
                world: Some(Vec2::ZERO),
                ..default()
            };
            let mut buttons = ButtonInput::default();
            buttons.press(MouseButton::Left);
            app.insert_resource(buttons);
            app.update();
            assert_eq!(app.world().resource::<Selection>().nodes, selected);
            assert_eq!(
                app.world().resource::<Current>().additions,
                additions.iter().copied().collect()
            );
        };
        click(a, &[a], &[b, c, d, e]);
        click(b, &[a, b], &[c, d]);
        // E shares a line with each node individually but not both together.
        click(e, &[a, b], &[c, d]);
        click(c, &[a, b, c], &[]);
        click(d, &[a, b, c], &[]);
        click(c, &[a, b], &[c, d]);
        click(b, &[a], &[b, c, d, e]);
        click(a, &[], &[]);
        click(solo, &[solo], &[]);
        click(a, &[solo], &[]);
    }
}

slint::include_modules!();

use slint::{Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::librarynew::Library;

mod dir;
// mod library;
mod librarynew;
mod player;

fn play_at(window: &MainWindow, player: &mut player::Player, index: usize) {
    let Some(track) = window.global::<PlayerState>().get_tracks().row_data(index) else {
        return;
    };

    let weak = window.as_weak();
    player::play_file(player, &track.path, move || {
        let _ = weak.upgrade_in_event_loop(|w| w.global::<PlayerState>().invoke_next());
    });

    let state = window.global::<PlayerState>();
    state.set_selected_index(index as i32);
    state.set_playing(player::playing(player));
    state.set_pos(0.0);
    state.set_dur(player.duration.map_or(0.0, |d| d.as_secs_f32()));
}

fn main() -> Result<(), slint::PlatformError> {
    let main_window = MainWindow::new()?;
    let weak_window = main_window.as_weak();

    let player = Rc::new(RefCell::new(player::new_player()));

    let init_dirs = dir::list_dirs().unwrap_or_default();

    let mut library = Library::open().expect("fuck");
    library.scan_all(&init_dirs, weak_window.clone());

    main_window.global::<PlayerState>().on_select_track({
        let weak_window = weak_window.clone();
        let player = player.clone();

        move |index| {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            play_at(&window, &mut player.borrow_mut(), index as usize);
        }
    });

    main_window.global::<PlayerState>().on_set_volume({
        let player = player.clone();

        move |volume| {
            player::set_volume(&mut player.borrow_mut(), volume);
        }
    });

    main_window.global::<PlayerState>().on_toggle({
        let weak_window = weak_window.clone();
        let player = player.clone();

        move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };

            player::toggle(&mut player.borrow_mut());

            let playing = player::playing(&player.borrow());
            window.global::<PlayerState>().set_playing(playing);
        }
    });

    main_window.global::<PlayerState>().on_next({
        let weak_window = weak_window.clone();
        let player = player.clone();

        move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            let next = window.global::<PlayerState>().get_selected_index() + 1;

            if next >= 0
                && (next as usize) < window.global::<PlayerState>().get_tracks().row_count()
            {
                play_at(&window, &mut player.borrow_mut(), next as usize);
            } else {
                player.borrow_mut().current = None;
                window.global::<PlayerState>().set_playing(false);
                window.global::<PlayerState>().set_pos(0.0);
            }
        }
    });

    main_window.global::<PlayerState>().on_previous({
        let weak_window = weak_window.clone();
        let player = player.clone();

        move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            let prev = window.global::<PlayerState>().get_selected_index() - 1;

            if prev >= 0 {
                play_at(&window, &mut player.borrow_mut(), prev as usize);
            }
        }
    });

    main_window.global::<PlayerState>().on_seek({
        let player = player.clone();
        move |secs| {
            player::seek(&player.borrow(), Duration::from_secs_f32(secs.max(0.0)));
        }
    });

    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), {
        let weak_window = weak_window.clone();
        let player = player.clone();
        move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            let player = player.borrow();
            if !player::playing(&player) {
                return;
            }
            window
                .global::<PlayerState>()
                .set_pos(player::pos(&player).as_secs_f32());
        }
    });

    // directory stuff

    let init_dirs_vec: Vec<SharedString> = init_dirs
        .iter()
        .map(|p| p.display().to_string().into())
        .collect();

    let dirs_thing: Rc<VecModel<SharedString>> = Rc::new(VecModel::from(init_dirs_vec));

    main_window
        .global::<DirsState>()
        .set_directories(ModelRc::from(dirs_thing.clone()));

    main_window.global::<DirsState>().on_add_directory({
        let dirs_thing = dirs_thing.clone();
        let weak_window = weak_window.clone();

        move || {
            let weak_window = weak_window.clone();

            let mut library = Library::open().expect("fuck");

            match dir::add_dir() {
                Ok(Some(chosen)) => {
                    dirs_thing.push(chosen.display().to_string().into());

                    let all_dirs = dir::list_dirs().unwrap_or_default();
                    std::thread::spawn(move || {
                        library.scan_all(&all_dirs, weak_window);
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!("wasn't able to add dir: {e}");
                }
            }
        }
    });

    main_window.global::<DirsState>().on_rm_directory({
        let dirs_thing = dirs_thing.clone();
        let weak_window = weak_window.clone();

        move |index| {
            let weak_window = weak_window.clone();
            let mut library = Library::open().expect("fuck");
            let index = index as usize;

            match dir::rm_dir(index) {
                Ok(()) => {
                    dirs_thing.remove(index);

                    let all_dirs = dir::list_dirs().unwrap_or_default();
                    std::thread::spawn(move || {
                        library.scan_all(&all_dirs, weak_window);
                    });
                }
                Err(e) => {
                    eprintln!("wasn't able to remove dir: {e}");
                }
            }
        }
    });

    main_window.global::<DirsState>().on_rl_dirs({
        let weak_window = weak_window.clone();

        move || {
            let weak_window = weak_window.clone();
            let mut library = Library::open().expect("fuck");
            let all_dirs = dir::list_dirs().unwrap_or_default();
            std::thread::spawn(move || {
                library.scan_all(&all_dirs, weak_window);
            });
        }
    });

    // theme mgmt

    let saved_theme = dir::get_theme().unwrap_or(dir::THEME_DARK);

    main_window
        .global::<styles>()
        .set_isDark(saved_theme == dir::THEME_DARK);

    main_window.global::<styles>().on_set_theme({
        move |is_dark| {
            let theme = if is_dark {
                dir::THEME_DARK
            } else {
                dir::THEME_LIGHT
            };

            if let Err(e) = dir::set_theme(theme) {
                eprintln!("theme save borked: {e}");
            }
        }
    });

    // window controls

    let window_state = main_window.global::<WindowState>();

    {
        let weak_window = weak_window.clone();
        window_state.on_minimize(move || {
            if let Some(window) = weak_window.upgrade() {
                window.window().set_minimized(true);
            }
        });
    }

    {
        let weak_window = weak_window.clone();
        window_state.on_toggle_fullscreen(move || {
            if let Some(window) = weak_window.upgrade() {
                let win = window.window();
                let is_fs = win.is_maximized();
                win.set_maximized(!is_fs);
            }
        });
    }

    {
        let weak_window = weak_window.clone();
        window_state.on_close(move || {
            if let Some(window) = weak_window.upgrade() {
                let _ = window.hide();
            }
        });
    }

    main_window.run()
}

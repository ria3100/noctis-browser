// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reordering spaces within their profile: Move Up and Move Down in the menus, dragging a space's
//! dot along the row at the bottom of the sidebar, and dragging a header of the all-spaces view.
//! Swift follows the drags and reports the space's new position when the mouse is released.

use crate::space::{self, Direction, ProfileId, SpaceId};
/// Moves `space` to `position` among its profile's spaces and updates every window and menu.
/// External agents that connect without naming a space keep the space they connected to.
pub(crate) fn move_space(space: &SpaceId, position: usize) {
    let agents_default = crate::agent::clients::default_space();
    if !space::move_within_profile(space, position) {
        return;
    }
    if crate::agent::clients::default_space() != agents_default {
        crate::agent::clients::set_default_space(&agents_default);
    }
    super::spaces::spaces_changed();
}

/// Moves `space` to `position` if its profile's spaces are still `order` (as a drag saw them).
pub(crate) fn move_space_in_order(space: &SpaceId, position: usize, order: &[String]) {
    let unchanged = space::profile_of(space).is_some_and(|profile| {
        order_of(&profile)
            .iter()
            .map(SpaceId::as_str)
            .eq(order.iter().map(String::as_str))
    });
    if unchanged {
        move_space(space, position);
    }
}

/// The position `space` takes when moved one place toward `direction`; `None` at the end of
/// its profile's spaces.
fn neighbor_position(space: &SpaceId, direction: Direction) -> Option<usize> {
    let (position, count) = space::position_in_profile(space)?;
    match direction {
        Direction::Previous => position.checked_sub(1),
        Direction::Next => Some(position + 1).filter(|next| *next < count),
    }
}

pub(crate) fn can_move(space: &SpaceId, direction: Direction) -> bool {
    neighbor_position(space, direction).is_some()
}

pub(crate) fn move_space_by(space: &SpaceId, direction: Direction) {
    if let Some(position) = neighbor_position(space, direction) {
        move_space(space, position);
    }
}

/// The IDs of `profile`'s spaces, in order.
fn order_of(profile: &ProfileId) -> Vec<SpaceId> {
    space::spaces_of(profile)
        .into_iter()
        .map(|s| s.id)
        .collect()
}

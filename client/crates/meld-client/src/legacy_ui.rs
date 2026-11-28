//! Bevy 0.20 deprecates `Button`/`Interaction` in favour of `ui_widgets::Button` + `Pressed`/
//! `Hovered`, which activate on RELEASE and insert neither `Interaction` nor `FocusPolicy::Block`.
//! Every handler here acts on PRESS, so this crate keeps the `Interaction` model, which
//! `ui_focus_system` still drives on any node that has one. Bevy's deprecated `Button` can't be
//! spawned from outside `bevy_ui`, so `Button` below is a local marker with the same required
//! components plus the screen-reader button role. Delete this module when moving to the new
//! model; 0.21 removes `Interaction`.
#![allow(deprecated)]

use accesskit::Role;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::{Component, Node};
use bevy::ui::FocusPolicy;

pub type Interaction = bevy::ui::Interaction;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(
    Node,
    FocusPolicy::Block,
    Interaction,
    AccessibilityNode(accesskit::Node::new(Role::Button))
)]
pub struct Button;

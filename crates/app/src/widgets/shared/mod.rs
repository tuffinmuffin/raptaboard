//! Helpers widgets share: the palette, hex colors and blending ([`colors`]), how alert levels look ([`alert_sign`]), the card they're drawn in ([`card`]), the box values are typed into
//! ([`entry`]), values as
//! text with their number and enum settings ([`format`](mod@format)), the settings many
//! widgets have ([`props`]), a robot seen from above with speed and spin arrows ([`robot_view`]), where a tap really was ([`pointer`](mod@pointer)), and the settings dialog's shared rows
//! ([`settings`]), color by value ([`value_colors`]), the scale bars and
//! gauges share ([`scale`]), and min, max and average under a number
//! ([`stats`]).

pub mod alert_sign;
pub mod border;
pub mod card;
pub mod choice_table;
pub mod colors;
pub mod convert;
pub mod entry;
pub mod format;
pub mod image_pick;
pub mod pointer;
pub mod props;
pub mod robot_view;
pub mod scale;
pub mod settings;
pub mod sharp_text;
pub mod sound_pick;
pub mod stats;
pub mod text_style;
pub mod value_colors;

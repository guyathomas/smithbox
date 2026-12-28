//! Public tool descriptions, defaults and argument order match the C# MCP catalogue.
use super::*;
pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::reads(
            "list_projectiles",
            "List projectiles",
            "Lists the projectile params (bullets, then spells) or, with param, that param's \
                rows. Edit a row with set_param_fields; see it fly with simulate_projectile.",
        )
        .option("param", Kind::Text, Value::Null, "Optional: a param from the list, to list its rows.")
        .option(
            "filter",
            Kind::Text,
            Value::Null,
            "Optional, with param: only rows whose ID or name contains this text.",
        )
        .option("offset", Kind::Integer, 0, "Skip this many rows. Default 0.")
        .option("limit", Kind::Integer, 200, "At most this many rows. Default 200.")
        .runs(list_projectiles),
        Tool::reads(
            "get_projectile",
            "Read a projectile",
            "Reads a projectile row as the simulation sees it: for a bullet, its flight values \
                (life, speed, gravity, homing, volleys…), attack, effects and child bullets (with \
                whether each row exists); for a spell, the bullets it casts. Field values \
                themselves are read with get_param_row.",
        )
        .input("param", Kind::Text, "Projectile param from list_projectiles.")
        .input("row", Kind::Integer, "Row ID.")
        .runs(get_projectile),
        Tool::reads(
            "simulate_projectile",
            "Simulate a projectile",
            "Runs the Projectile Editor's flight simulation for a bullet or spell row, \
                including unsaved param edits: every projectile spawned (chains, intervals, \
                volleys), when and how each ended, where it went, and the hits it did. The shooter \
                stands at the origin facing +Z, Y up. Settings default to the editor's; any given \
                here apply to this run only.",
        )
        .input("param", Kind::Text, "Projectile param from list_projectiles.")
        .input("row", Kind::Integer, "Row ID.")
        .option("disabledBullets", Kind::Integers, Value::Null, "Optional, for a spell: bullet IDs to leave out.")
        .option("launchHeight", Kind::Number, Value::Null, "Optional: launch height in metres.")
        .option("orientation", Kind::Text, Value::Null, "Optional: 'forward', 'down' or 'up'.")
        .option("groundCollision", Kind::Flag, Value::Null, "Optional: whether bullets hit the ground.")
        .option("wall", Kind::Flag, Value::Null, "Optional: place a wall in front (true/false).")
        .option("wallDistance", Kind::Number, Value::Null, "Optional: the wall's distance in metres.")
        .option("target", Kind::Flag, Value::Null, "Optional: place a target (true/false).")
        .option("targetPosition", Kind::Text, Value::Null, "Optional: the target's position as 'x, y, z'.")
        .option("targetMotion", Kind::Text, Value::Null, "Optional: 'still', 'strafe', 'advance' or 'circle'.")
        .option("targetSpeed", Kind::Number, Value::Null, "Optional: the target's speed in m/s.")
        .option("surface", Kind::Text, Value::Null, "Optional: what a hit lands on: 'map', 'character' or 'water'.")
        .option("seed", Kind::Integer, Value::Null, "Optional: the random seed (spread, random life and angles).")
        .option("distanceScale", Kind::Number, Value::Null, "Optional: the weapon's range multiplier.")
        .option(
            "sampleEvery",
            Kind::Number,
            Value::Null,
            "Optional: also list each projectile's position every this many seconds (at least 0.1).",
        )
        .runs(simulate_projectile),
        Tool::reads(
            "select_projectile",
            "Show a projectile",
            "Opens a bullet or spell row in the Projectile Editor, to show its flight to the \
                user. Changes no data.",
        )
        .input("param", Kind::Text, "Projectile param from list_projectiles.")
        .input("row", Kind::Integer, "Row ID.")
        .runs(select_projectile),
    ]
}

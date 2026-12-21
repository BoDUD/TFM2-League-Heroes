#!/usr/bin/env python3
"""Illaoi's pulled Spirit as a targetable unit: league/champions/league_illaoi_soul_body#sheet.png + #anim.fanim.

    python tools/art/unit_illaoi_soul.py [--check] [--preview <png>]

The add-on league_illaoi spawns a targetable enemy-team unit under this name at the torn-out spirit's spot so Illaoi,
her tentacles and her allies can hit and kill the spirit directly (echoing post-mitigation HP lost to the champion and
shattering into a slowed Vessel on death). The champion-specific sculpted ghost silhouette (league_illaoi_souls) is
drawn at the same spot by the add-on, so this unit's own idle/run/attack/hit frames stay transparent (3x3 blank round
the pivot) while its real HP bar and hitbox anchor on the spirit's position.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unit_frames as U  # noqa: E402

OUT = os.path.join(U.CHAMPIONS, "league_illaoi_soul_body")


def build():
    e = U.blank()
    return {
        "idle": [(e, 400)],
        "run": [(e, 400)],
        "attack": [(e, 200)],
        "hit": [(e, 120)],
        "dead": [(e, 180)],
    }


if __name__ == "__main__":
    U.run("league_illaoi_soul_body", OUT, build)

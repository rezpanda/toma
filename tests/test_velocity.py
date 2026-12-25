import numpy as np
import pytest

from auto_sample.velocity import assign, zones


def _check_zones(vs):
    z = zones(vs)
    assert z[0][0] == 1 and z[-1][1] == 127
    for (lo, hi), (lo2, _) in zip(z, z[1:]):
        assert lo <= hi and hi + 1 == lo2
    for v, (lo, hi) in zip(sorted(vs), z):
        assert lo <= v <= hi


@pytest.mark.parametrize("mode", ["spread", "strict", "rank"])
def test_modes_give_distinct_monotonic_velocities(mode):
    rng = np.random.default_rng(0)
    levels = list(np.concatenate([rng.uniform(-2, 0, 40), rng.uniform(-30, -20, 5)]))
    vel = assign(levels, mode)
    kept = [(lv, v) for lv, v in zip(levels, vel) if v is not None]
    vs = [v for _, v in kept]
    assert len(set(vs)) == len(vs) and all(1 <= v <= 127 for v in vs)
    kept.sort()
    assert [v for _, v in kept] == sorted(vs)  # louder never gets a lower velocity
    _check_zones(vs)


def test_spread_keeps_every_hit_and_stays_near_level():
    levels = [0.0, -0.2, -0.4, -18.0, -36.0]
    vel = assign(levels, "spread")
    assert None not in vel
    assert vel[0] == 127
    assert abs(vel[3] - 64) <= 2 and vel[4] <= 3


def test_strict_drops_hits_on_the_same_velocity():
    vel = assign([0.0, -0.01, -0.02, -18.0], "strict")
    assert sum(v is not None for v in vel) == 2


def test_more_than_127_hits_are_capped():
    vel = assign(list(np.linspace(-30, 0, 300)), "spread")
    assert sum(v is not None for v in vel) == 127


def test_layer_cap_keeps_loudest_and_softest():
    levels = list(np.linspace(-30, 0, 135))
    vel = assign(levels, "spread", max_layers=64)
    assert sum(v is not None for v in vel) == 64
    assert vel[0] is not None and vel[-1] == 127  # extremes always survive


def test_zones_two_layers():
    assert zones([10, 20]) == [(1, 15), (16, 127)]

"""Mirroring helper shared by the retopology and assembly stages."""
import numpy as np


def mirrored(v, F):
    """Full mesh from the left half: midline vertices (x == 0) are shared. Returns v, F, mirror map."""
    n = len(v); mid = v[:, 0] == 0
    mir = np.arange(n); mir[~mid] = n + np.arange((~mid).sum())
    vf = np.vstack([v, v[~mid] * np.array([-1, 1, 1], np.float32)]).astype(np.float32)
    full = np.arange(len(vf)); full[:n] = mir; full[mir] = np.arange(n)
    return vf, np.vstack([F, mir[F][:, ::-1]]), full

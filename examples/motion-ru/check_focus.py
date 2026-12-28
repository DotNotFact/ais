"""Local AIS storyboard probes. Run on preview.mp4 or audit-canvas --full gray."""
import sys
from pathlib import Path
import numpy as np
from compare import decode, H, W


def focus(frames):
    # Layer transforms alone cannot catch excessive blur, obscured gaps or a
    # bright spinner competing with the failed line. Sample the composited art.
    y, x = np.indices((H, W))
    radius = np.hypot(x + .5 - W/2, y + .5 - H/2)
    edge = abs(np.diff(frames[307:314], axis=2))
    rings = edge[:, (radius[:, :-1] > 28) & (radius[:, :-1] < 47)]
    clearance = frames[451:468, (radius > 7) & (radius < 10)]
    error = frames[579:604, 42:48, 31:68]
    dial = frames[579:604, 19:52, 80:112]
    return {
        "discernible rim edges": float(np.percentile(rings, 95)) >= 30,
        "light gap around submit": float(np.percentile(clearance, 25)) >= 165,
        "error brighter than dial": np.percentile(error, 99) > 2*np.percentile(dial, 99),
    }


if __name__ == "__main__":
    source = Path(sys.argv[1])
    frames = (np.fromfile(source, np.uint8).reshape(-1, H, W).astype(float)
              if source.suffix == ".gray" else decode(source, ""))
    if len(frames) < 675:
        raise ValueError("Incomplete check scene")
    checks = focus(frames)
    for key, passed in checks.items():
        print(key, "PASS" if passed else "FAIL")
    sys.exit(0 if all(checks.values()) else 2)

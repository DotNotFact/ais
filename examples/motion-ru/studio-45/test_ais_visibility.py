"""Decode the supplied MP4. Mutations exist only in the test arrays."""
from pathlib import Path
import os
import unittest
import numpy as np
from ais_visibility import BUTTON, LAST_LINE, button_geometry, button_margin, line_margin, line_cells, decode

VIDEO = Path(os.environ.get("AIS_STUDIO_VIDEO", "AIS-studio.mp4"))


def sample(window, number):
    if not VIDEO.exists() and "AIS_STUDIO_VIDEO" not in os.environ:
        with np.load(Path(__file__).with_name("studio-samples.npz"),allow_pickle=False) as fixture:
            return fixture[str(number)].copy()
    [(frame, data)] = list(decode(VIDEO, (number, number, window[2])))
    if frame != number:
        raise AssertionError(frame)
    return data.copy()


@unittest.skipUnless(VIDEO.exists() or "AIS_STUDIO_VIDEO" in os.environ or
                     Path(__file__).with_name("studio-samples.npz").exists(),
                     "requires local AIS-studio.mp4 or private studio-samples.npz")
class DecodedChecks(unittest.TestCase):
    def test_button_contact_and_crop(self):
        for frame in (501, 600, 603, 675):
            with self.subTest(frame=frame):
                image = sample(BUTTON, frame)
                self.assertGreaterEqual(button_margin(image, frame), .94)
                x, _, r = button_geometry(frame)
                image[:, :round(x - BUTTON[2][0] - r * .7)] = 0
                self.assertLess(button_margin(image, frame), .94)

    def test_cut_one_character_after_camera_transform(self):
        for frame in (790, 820, 890, 934):
            with self.subTest(frame=frame):
                image = sample(LAST_LINE, frame)
                self.assertGreaterEqual(line_margin(image, frame), .01)
                x, y, x1, y1 = list(line_cells(frame))[-1]
                image[y:y1, x:x1] = 0
                self.assertLess(line_margin(image, frame), .01)

    def test_audit_mutations(self):
        image = sample(BUTTON, 640)
        x, y, radius = button_geometry(640)
        cx = round(x - BUTTON[2][0])
        cy = round(y - BUTTON[2][1])
        no_arrow = image.copy()
        no_arrow[cy-60:cy+60,cx-60:cx+60] = (32,70,230)
        self.assertLess(button_margin(no_arrow, 640), .94)
        image[:, :round(cx-.89*radius)] = 0
        self.assertLess(button_margin(image, 640), .94)
        image = sample(LAST_LINE, 820)
        x,y,r,d = list(line_cells(820))[-1]
        image[y:d,x+round((r-x)*.45):r] = 0
        self.assertLess(line_margin(image, 820), .01)
        image[:] = 255
        self.assertLess(line_margin(image, 820), .01)

    def test_vertical_crop(self):
        frame = 820
        image = sample(LAST_LINE, frame)
        self.assertGreaterEqual(line_margin(image, frame), .01)
        self.assertEqual(line_margin(image[:145], frame), 0.)

if __name__ == "__main__":
    unittest.main()

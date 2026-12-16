"""Intel's gaze-estimation-adas-0002 (Open Model Zoo, Apache-2.0) on the lamp's face path (lampface.Face), float,
onnxruntime. A port of the Open Model Zoo C++ gaze demo's preprocessing (demos/gaze_estimation_demo/cpp, 2024):

- eye boxes (eye_state_estimator.cpp, createEyeBoundingBox): from each eye's two corners rounded to whole pixels,
  a square of side int(1.8 * |p1 - p2|) about the corners' (rounded) midpoint, cut from the BGR frame (one change:
  where the square leaves the frame, the edge pixels are repeated; the demo would throw);
- roll alignment (gaze_estimator.cpp, on by default in the demo): each eye square is turned by the head's roll
  (cv::getRotationMatrix2D about (w/2, h/2), bilinear, BORDER_REPLICATE), the network gets roll 0, and its unit
  gaze vector is turned back: x' = x cos r + y sin r, y' = -x sin r + y cos r;
- each square is resized to 60x60 with bicubic (ie_wrapper.cpp) and fed as B, G, R planes, 0..255, no scaling
  (the network's own first Multiply/Add normalises);
- head_pose_angles = (yaw, pitch, roll) in degrees as head-pose-estimation-adas-0001 gives them.

Conventions, checked with numbers (README "Conventions"):
- head angles: Intel's yaw is the face's forward turned to the picture's right (+), pitch turned down (+), roll the
  eye line turned clockwise on the screen (its picture-right end lower, +): the same signs as lampface's pose once
  that pose is put back in the frame's axes (lampface fits R in the mesh crop, which is turned by crop_roll_deg).
  Intel's own head-pose-estimation-adas-0001 against ours on 3766 MPIIFaceGaze photos: r +0.86 / +0.89 / +0.88,
  slopes +0.76 / +1.32 / +0.89; our roll against MPIIFaceGaze's 2D eye line r +0.98, slope 1.02.
- output gaze_vector (normalised): x to the picture's right, y up, and looking into the camera reads (0, 0, -1):
  the camera is at -z (Intel's README words it "z from the eyes to the camera"; the network's vector and the
  demo's gazeVectorToGazeAngles, which gives (0, 0) for (0, 0, -1), say otherwise). to_camera_deg is the angle to
  -z. Against MPIIFaceGaze's gaze: yaw atan2(x, -z) r +0.86, pitch asin(-y) r +0.62, both positive.
- left_eye_image is the picture-left eye (the person's right eye; Face Mesh 33/133), as the demo's 98-point
  landmarks 60/64 give it; swapping the eyes costs 11 points of balanced accuracy on MPIIFaceGaze.

    g = IntelGaze(onnx_path)
    r = g.angles(frame_rgb, face.read(frame_rgb))
    # None, or dict(gaze_vec=[x, y, z], to_camera_deg (angle to -z), yaw_deg (to the picture's right of the camera),
    #               pitch_deg (below the camera), head=(yaw, pitch, roll) of the face in the frame)
"""
import math
import numpy as np, cv2, onnxruntime as ort

LEFT, RIGHT = (33, 133), (362, 263)   # picture-left eye (the person's right) and picture-right eye, Face Mesh V2


def frame_pose(face_read):
    """lampface's pose put back in the frame's axes (its R is fitted in the mesh crop, turned by crop_roll_deg):
    (yaw, pitch, roll) degrees, Intel's convention (= lampface's): forward to the picture's right +, down +, eye line
    clockwise on screen +."""
    a = math.radians(face_read['crop_roll_deg']); cs, sn = math.cos(a), math.sin(a)
    R = np.array([[cs, -sn, 0], [sn, cs, 0], [0, 0, 1.0]]) @ np.asarray(face_read['pose']['R'], float)
    f = R @ np.array([0, 0, -1.0])
    x = R @ np.array([1.0, 0, 0])
    return (math.degrees(math.atan2(f[0], -f[2])), math.degrees(math.asin(max(-1.0, min(1.0, f[1])))),
            math.degrees(math.atan2(x[1], x[0])))


def demo_box(p1, p2, scale=1.8):
    """createEyeBoundingBox: cv::Point2i corners (cvRound), side int(scale * |p1 - p2|), midpoint (p1 + p2) / 2
    rounded, x = mid.x - side / 2 (integer division)."""
    p1 = np.round(np.asarray(p1, float)); p2 = np.round(np.asarray(p2, float))
    side = int(scale * float(np.linalg.norm(p1 - p2)))
    mid = np.round((p1 + p2) / 2.0).astype(int)
    return int(mid[0]) - side // 2, int(mid[1]) - side // 2, side


def demo_eye(frame_bgr, p1, p2, roll_deg, scale=1.8, roll_align=True):
    """The demo's eye input: the square cut, turned by the roll, resized to 60x60 (bicubic). uint8 60x60x3 BGR, or
    None when the square is empty. Where the square leaves the frame (the demo's cv::Mat(image, rect) would throw;
    on the lamp a face near the top edge does this), the frame's edge pixels are repeated (BORDER_REPLICATE, as the
    demo's own rotation fills its corners)."""
    x, y, side = demo_box(p1, p2, scale)
    H, W = frame_bgr.shape[:2]
    if side <= 0:
        return None
    if x < 0 or y < 0 or x + side > W or y + side > H:
        if max(0, y) >= min(H, y + side) or max(0, x) >= min(W, x + side):  # the square misses the frame
            return None
        t, l = max(0, -y), max(0, -x)
        b, r = max(0, y + side - H), max(0, x + side - W)
        frame_bgr = cv2.copyMakeBorder(frame_bgr[max(0, y):min(H, y + side), max(0, x):min(W, x + side)],
                                       t, b, l, r, cv2.BORDER_REPLICATE)
        x, y = 0, 0
    eye = np.ascontiguousarray(frame_bgr[y:y + side, x:x + side])
    if roll_align:
        M = cv2.getRotationMatrix2D((float(side // 2), float(side // 2)), float(roll_deg), 1.0)
        eye = cv2.warpAffine(eye, M, (side, side), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    return cv2.resize(eye, (60, 60), interpolation=cv2.INTER_CUBIC)


def warp_eye(frame_bgr, p1, p2, roll_deg, scale=1.8):
    """A one-step alternative (not the demo's): the same square, unrounded, sampled once, bilinear, straight into
    60x60 along the roll-turned axes. For the crop-sensitivity check."""
    p1 = np.asarray(p1, float); p2 = np.asarray(p2, float)
    side = scale * float(np.linalg.norm(p1 - p2)); c = (p1 + p2) / 2
    a = math.radians(roll_deg); cs, sn = math.cos(a), math.sin(a)
    g = (np.arange(60) + 0.5) * side / 60 - side / 2
    P, Q = np.meshgrid(g, g)
    mx = (c[0] + P * cs - Q * sn).astype(np.float32); my = (c[1] + P * sn + Q * cs).astype(np.float32)
    return cv2.remap(frame_bgr, mx, my, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)


def planes(eye):
    return eye.transpose(2, 0, 1)[None].astype(np.float32)


class IntelGaze:
    def __init__(self, onnx_path, threads=1, scale=1.8, roll_align=True, crop='demo', swap_eyes=False,
                 head_sign=(1, 1)):
        o = ort.SessionOptions(); o.intra_op_num_threads = threads; o.inter_op_num_threads = 1
        self.sess = ort.InferenceSession(onnx_path, o, providers=['CPUExecutionProvider'])
        self.scale, self.roll_align, self.crop, self.swap, self.head_sign = scale, roll_align, crop, swap_eyes, head_sign

    def inputs(self, frame_rgb, face_read):
        """The network's three inputs for one face, or None: dict(left_eye_image, right_eye_image,
        head_pose_angles) plus the roll used and the frame pose."""
        if face_read is None or 'frame_xy' not in face_read:
            return None
        xy = np.asarray(face_read['frame_xy'], float)
        yaw, pitch, roll = frame_pose(face_read)
        bgr = frame_rgb[:, :, ::-1]
        eyes = []
        for i1, i2 in ((RIGHT, LEFT) if self.swap else (LEFT, RIGHT)):
            if self.crop == 'demo':
                e = demo_eye(bgr, xy[i1], xy[i2], roll, self.scale, self.roll_align)
            else:
                e = warp_eye(bgr, xy[i1], xy[i2], roll if self.roll_align else 0.0, self.scale)
            if e is None:
                return None
            eyes.append(planes(e))
        head = np.array([[self.head_sign[0] * yaw, self.head_sign[1] * pitch, 0.0 if self.roll_align else roll]],
                        np.float32)
        return dict(left_eye_image=eyes[0], right_eye_image=eyes[1], head_pose_angles=head), roll, (yaw, pitch, roll)

    def from_inputs(self, feed, roll):
        g = self.sess.run(None, feed)[0][0].astype(np.float64)
        g = g / np.linalg.norm(g)
        if self.roll_align:
            r = math.radians(roll); cs, sn = math.cos(r), math.sin(r)
            g = np.array([g[0] * cs + g[1] * sn, -g[0] * sn + g[1] * cs, g[2]])
        return g

    def angles(self, frame_rgb, face_read):
        got = self.inputs(frame_rgb, face_read)
        if got is None:
            return None
        feed, roll, head = got
        g = self.from_inputs(feed, roll)
        # Looking into the camera reads (0, 0, -1): the camera is at -z (see the module's note).
        return dict(gaze_vec=g.tolist(), to_camera_deg=math.degrees(math.acos(max(-1.0, min(1.0, -g[2])))),
                    yaw_deg=math.degrees(math.atan2(g[0], -g[2])), pitch_deg=math.degrees(math.asin(max(-1.0, min(1.0, -g[1])))),
                    head=head)

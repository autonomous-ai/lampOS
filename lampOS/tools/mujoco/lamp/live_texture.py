"""Push frames into a MuJoCo texture each render (sim-2, pilot). The screen's material uses texture `screen_tex` (a 2d RGB texture of
the frame's size, declared in the XML: <texture name="screen_tex" type="2d" builtin="flat" rgb1="0 0 0" width=W height=H/>).
  tex = LiveTexture(model, renderer, "screen_tex"); tex.update(rgb_uint8_HxWx3)   # then renderer.update_scene(...); renderer.render()
The frame is written into model.tex_data and uploaded with mjr_uploadTexture on the renderer's GL context (call it from the thread that renders).
Nothing here saves or logs a frame."""
import numpy as np, mujoco

class LiveTexture:
    def __init__(self, model, renderer, name):
        self.model, self.renderer = model, renderer
        self.id = mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_TEXTURE, name)
        if self.id < 0: raise ValueError("no texture named %r" % name)
        self.w, self.h, self.nc = int(model.tex_width[self.id]), int(model.tex_height[self.id]), int(model.tex_nchannel[self.id])
        self.adr = int(model.tex_adr[self.id])
        if self.nc != 3: raise ValueError("texture must be RGB (3 channels), has %d" % self.nc)

    def update(self, rgb):
        """rgb: uint8 array (h, w, 3), top row first (as a camera gives it). Resized by nearest neighbour if the size differs."""
        a = np.asarray(rgb, dtype=np.uint8)
        if a.shape[:2] != (self.h, self.w):
            ys = (np.arange(self.h) * a.shape[0] // self.h); xs = (np.arange(self.w) * a.shape[1] // self.w); a = a[ys][:, xs]
        # MuJoCo's 2d texture row 0 is the bottom of the image on a plane facing +z: flip vertically so the picture reads upright.
        self.model.tex_data[self.adr:self.adr + self.w * self.h * 3] = a[::-1].reshape(-1)
        ctx = self.renderer._mjr_context
        mujoco.mjr_uploadTexture(self.model, ctx, self.id)

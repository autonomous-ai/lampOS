# Orange Pi lamp image

`robots/lamp/imager/` builds a lamp setup image from the base disk image, the
[shipped file list](../../../os/deploy/image/shipped.json) and a signed release.
Use a dedicated build host with Docker. The [Makefile](Makefile) runs a
privileged container and replaces its staging directory.

Place the base image at `input/lamp/golden-opi-dev.img.xz` in this folder.
From the repository root, supply the release verification **public** key.

```sh
make -C robots/lamp/imager build-v2 LAMPOS_UPDATE_KEY=/absolute/path/to/key.pub
```

The default compressed image goes under `output/lamp-v2/` in this directory.
See the [image builder](build-orangepi-v2.sh) for its inputs and setup steps.

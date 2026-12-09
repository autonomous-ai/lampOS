The hardware lead's HAT v2 code (HAT_v2_dev_handoff_dec08, `code/`), unchanged: the files
`../hatv2-setup.sh` uses. `services/install_amp_auto.sh` installs lamp-amp-auto (the TPA3138 amp
unmuted while the ReSpeaker Lite plays, MUTE_AMP on gpiochip0 line 37); `services/install_fan.sh`
installs lamp-fan (the fan by SoC temperature on pwm5, inverted); `config/udev-90-lamp-hat.rules`
is the servo adapter's /dev/lamp_servo link.

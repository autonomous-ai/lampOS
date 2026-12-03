#!/bin/sh
# askpass for the sshpass stand-in: the password given with -p (lamps and opidev1 use orangepi)
if [ -n "$SSHPASS_PW" ] && [ "$SSHPASS_PW" != x ]; then echo "$SSHPASS_PW"; else echo orangepi; fi

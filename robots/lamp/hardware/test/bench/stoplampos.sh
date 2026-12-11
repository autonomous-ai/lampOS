systemctl stop lamp-update
systemctl stop lampos-setup-done.path
systemctl stop lampos.target
for u in $(systemctl list-units --no-legend --plain 'lamp-*' 'lampos-*' | awk '{print $1}'); do systemctl stop "$u"; done
systemctl list-units --no-legend --plain --state=active 'lamp-*' 'lampos-*' | awk '{print "still:", $1}'
echo lampOS stopped

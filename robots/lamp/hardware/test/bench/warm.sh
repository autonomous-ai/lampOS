journalctl -u lamp-body --since 12:09 --until 14:56:31 --no-pager -o short | grep warmth > /tmp/w.txt
awk '{t=substr($3,1,4); if(t!=p){i=index($0,"stand "); print $3, substr($0,i,150); p=t}}' /tmp/w.txt
echo "--- share of status lines standing (stand 1.00) vs folded (0.00):"
grep -c 'stand 1.00' /tmp/w.txt; grep -c 'stand 0.00' /tmp/w.txt; wc -l < /tmp/w.txt

#!/bin/bash
/home/orangepi/factory-run.sh note 09c4 "BURN_IN_NOTE=PASS 76C was with outside airflow on the lamp (kyle-aus, 14 Nov 2026)" "SHIP=approved by kyle-aus 14 Nov 2026 despite the airflow-assisted heat pass" >/dev/null && grep -E "^(BURN_IN|SHIP)" /var/lib/lamp-test/factory.env

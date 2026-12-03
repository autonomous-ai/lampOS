#!/bin/bash
curl -sS -m 20 -H @<(printf 'x-api-key: %s\n' "$(cat /run/lamp-test/device-tests.key)") "https://campaign-api.autonomous.ai/api/v1/device-tests?device_type=13&mac=$(hostname)&limit=5"

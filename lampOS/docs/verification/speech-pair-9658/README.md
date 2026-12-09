# Silent first-piece speech comparison for #9658

The holder runs the reviewed tar on lamp-dbda in its booked silent slot. From a directory containing the extracted files, run `python3 -I holder.py --run NEW_RESULT_DIRECTORY`. The probe needs the existing Python 3.11+ and the same private configuration and service credential access as the voice. Verify the separately published tar SHA-256 before extraction. The host sealing command is `python3 -I build_kit.py VERIFIED_ARM64_LAMP_VOICE NEW_TAR`. Compare the executable digest to the selected workflow build’s SHA256SUMS. The standalone binary is never installed as a service.

One warm-up pair precedes 20 distinct scored phrases. Each pair sends exactly the same synthetic text with the same configured lamp voice and ElevenLabs v4 Turbo. HTTP sets the product speed of 1.0. The dialogue protocol takes the voice ID and supplies no speed field. Both request mono 24 kHz PCM. A single persistent HTTP client must return the warm-up connection on every scored reply. Both arms simulate a 400 ms interval before the piece becomes ready. The dialogue arm starts DNS, TCP and certificate-validated TLS at the beginning of that interval. It sends its authenticated WebSocket upgrade and all application frames only after the piece becomes ready. The remaining transport and upgrade share one 400 ms post-ready deadline. One arm finishes before the other begins. Odd scored pairs start with dialogue. Both arms use a single resolved company relay. A refusal, reconnect, incomplete body, missing dialogue final or timeout stops the run without a fallback call.

The first seven numeric fields are pair (zero is warm-up), position, arm (0 HTTP, 1 dialogue), status (0 success), piece-ready to first audio in microseconds, piece-ready to completion in microseconds, and PCM byte count. Four more microsecond fields record actual preparation lead, DNS/TCP/TLS from dial start, authenticated upgrade duration, and piece-ready to open. HTTP writes zero for the last three. The reducer requires a 400–500 ms observed lead in both arms and a successful opening within 400 ms after readiness. It also reports dial-start to first PCM for dialogue and the analogous full interval for HTTP. Code 7 means transport remained incomplete at the post-ready deadline. A failure writes a status code where possible. Codes 1–6 cover configuration, transport, reuse, invalid audio, overall timeout and upgrade timeout. HTTP status codes pass through separately. The holder retains only numeric rows and service receipts. No sound plays or is saved. A clean full run yields a report with arm medians, p90s and paired HTTP-minus-dialogue savings by order. Regenerate it using `python3 -I holder.py --report RESULT/rows.txt`. Partial runs yield coverage and a failure location only. These clocks measure provider audio availability. Speech quality and the Friday acoustic target require separate measurements.

Residual transport after readiness plus upgrade must fit the observed post-ready interval. The comparison allows 1 µs of rounding when subtracting independently truncated clock values. The 400 ms absolute budget remains strict.

### HTTP 101 in the relay log and a client timeout

A host test sends the HTTP 101 status and all required WebSocket response
fields immediately. With the blank line completing the response 40 ms later,
the original client accepts the upgrade, sends its four frames and receives
four synthetic PCM bytes. With the blank line withheld, the client reaches
the shared 400 ms deadline, returns status 6 and closes before it sends an
application frame. All five probe controls pass on loopback. The two
conditions establish what the client needs to accept the response. The
retained relay log gives no arrival time for the complete response at the
lamp. The device run yielded zero scored pairs. [Client and relay clocks](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540218318)

Trên máy thử, khi dòng trống kết thúc phản hồi HTTP 101 tới sau 40 ms,
máy khách mở được WebSocket và nhận bốn byte âm thanh tổng hợp. Khi giữ
lại dòng trống, máy khách hết hạn 400 ms và đóng kết nối trước khi gửi
nội dung. Nhật ký của máy chủ chưa xác định được lúc toàn bộ phản hồi tới
đèn. Lần chạy trên đèn có 0 cặp đo được.

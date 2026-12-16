# Tên chương trình trong các hướng dẫn vận hành và kiểm thử

Tra theo công việc để tìm lệnh và đường dẫn sau khi [đổi tên trên đèn](renamed-build_vi.md).
Mỗi liên kết dẫn đến tài liệu gốc của phần tương ứng. Giữ nguyên tên trong nhật ký,
tên máy, gói đã phát hành và kết quả đo của bản cũ.

## Biên dịch và kết nối

- [Workspace Rust](../../README.md). Từ thư mục `os/`, chạy `cargo build -p pai-voice`
  để tạo `target/debug/pai-voice`. Riêng gói `pai-update` vẫn tạo chương trình
  `lamp-update`. Để đo độ trễ IPC với 1.000 mẫu, chạy
  `cargo run --release -p pai-ipc --bin pai-ipc-probe -- --samples 1000`.
- [Bus](../bus.md). Dùng `pai-bus` để xem các chủ đề. Theo [quy tắc tạo thư mục](../../deploy/product/pai.conf),
  `/run/pai-bus` trỏ tới `/run/lampos-bus`, thư mục thật mà trình cập nhật vẫn dùng.
  Chủ sở hữu và nhóm là `root:pai`, quyền `2770`. Bit setgid giúp các mục mới
  kế thừa nhóm. Dịch vụ sản phẩm dùng `ProtectSystem=strict` cần khai báo
  `ReadWritePaths=/run/pai-bus` để gửi hoặc nhận tin.
- [Thân robot Reachy Mini](../../../robots/reachy-mini/body/README.md).
  [Bản tiếng Việt](../../../robots/reachy-mini/body/README_vi.md) hướng dẫn chạy
  `/opt/pai/robots/reachy-mini/body/main.py`, cấp quyền truy cập bus cho người dùng
  `pai` và kiểm tra socket `/run/pai-body/mood.sock`.

### Chạy thử trên máy tính

Theo [hướng dẫn phát triển](../develop.md), khởi động trình mô phỏng bằng
`os/tools/native-sim.sh` từ thư mục gốc. Mở cửa sổ dòng lệnh thứ hai để lấy mã
ghép đôi và mã PIN. Tên thư mục bộ nhớ đệm vẫn giữ nguyên. Gói cũ chứa `lamp-sim`.

```sh
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) exit 1 ;;
esac
bundle="${XDG_CACHE_HOME:-$HOME/.cache}/lampos-sim/bin/lamp-sim-$platform"
sim="$bundle/pai-sim"
[ -x "$sim" ] || sim="$bundle/lamp-sim"
"$sim" code ~/.lampsim/native
```

Sau khi ghép đôi, chạy `first.py` mà không đặt `LAMPOS_HOME`.
Dùng `"$sim" people 1 ~/.lampsim/native` để mô phỏng một người bước vào phòng
và `"$sim" hear "good night lamp" ~/.lampsim/native` để mô phỏng lời nói.

### Dùng đèn thật

- [Đo thời gian khởi động SDK](../../../sdk/guide/start-timing.md). Trong phép đo này,
  máy tính và đèn dùng chung mạng. Bật **Connect SDK** trong ứng dụng hoặc dùng
  `sudo pai-setup kit on` trên đèn. Thay tên máy trong
  `ROBOT=lamp-1a2b.local pai echo voice/mute --once`. Nếu thấy `reason: sleep`,
  hãy chạm vào đầu đèn hoặc bật lại micrô trong ứng dụng trước khi đo.
  Xong việc, chạy `sudo pai-setup kit off`.
- [Đối chiếu ví dụ trong hướng dẫn](../../tools/guide-parity/TEST.md).
  Giữ khóa sử dụng đèn trong suốt phép thử. Dùng
  `sudo /opt/pai/setup/current/pai-setup kit on` trước khi ghi và
  `sudo /opt/pai/setup/current/pai-setup kit off` trước khi trả khóa.
  Container hiện chạy cả `pai-actions` và `pai-expression`. Kết quả cũ của
  28 chương trình chưa được đo lại trên container này.

## Giọng nói và chẩn đoán

- [Báo cáo đám mây](../cloud.md). `voice_turn_ms` đo thời gian từ lúc xác định
  người dùng đã nói xong đến âm thanh đầu tiên của câu trả lời. Giá trị tương ứng
  với `after_decision_ms` trong `answer_first_audio`. Không tính lời đèn tự nói.
  `pai-voice` khởi động không có bộ phát `voice/turn_time`. Chỉ đặt biến môi trường
  không bật được bộ đếm. Xem [định dạng bộ đếm](report-counters_vi.md).
- [Theo dõi nhiệt độ](../health.md). Ví dụ ở 96 °C, ba tiến trình bận nhất là
  `pai-eyes` 44%, `pai-voice` 20% và `pai-turn-end` 14% tính theo một lõi.
  Cảnh báo bắt đầu từ 95 °C và hết khi giảm xuống dưới 92 °C. Giới hạn tốc độ
  do làm mát kéo dài 60 giây là lỗi. Các số đo trong ví dụ thuộc lần đo cũ.
- [Kiểm thử thời gian thực](../realtime-tests.md). Mục 2.5 kiểm tra trạng thái
  đường truyền lúc sẵn sàng bằng phép thử
  `coordinator::tests::pilot_faults::readiness_publishes_the_link_state_it_was_validated_against`
  trong `pai-voice`.
- [Chạy trực tiếp](../live-runtime.md) và [kiểm tra vòng đèn](../ring-choreography.md).
  Hai lệnh dưới đây là hai ví dụ riêng. Mỗi lần chạy chẩn đoán kéo dài 45 giây,
  có ghi âm và giới hạn kênh ở 24. Chỉ thực hiện khi được phép ghi âm.
  Dùng tệp cấu hình riêng và thư mục đầu ra mới cho từng lần.

```sh
target/release/pai-voice directed /absolute/private/provider.json 45 /new/private/ring-run --diagnostics --ring-channel-ceiling 24
target/release/pai-voice directed /absolute/private/provider.json 45 /new/private/run --diagnostics --ring-channel-ceiling 24
```

## Mô hình

Các tệp mô hình thị giác được cài ở `/opt/pai/eyes/models/`. Đường dẫn trong
kho mã nguồn và đường dẫn cài trên đèn có thể khác nhau.

| Tài liệu | Chương trình và dữ liệu |
|---|---|
| [Biểu cảm khuôn mặt](../../../models/blendshapes/SOURCE.md) | `pai-eyes --seems-blendshapes` dùng cùng `--mouth-model`. `lamp-update install` cài `face_blendshapes.onnx` (1.882.583 byte) từ bản `models-2026-10-16`. |
| [Chuyển động miệng](../../../models/mouth/SOURCE.md) | `pai-eyes --mouth-model` đọc `face_mesh_v2.onnx` (4.915.552 byte) từ cùng bản phát hành. Kết quả vào nhật ký. Với `PAI_EYES_SPEAKING=on`, trường `speaking` của khuôn mặt ghi `from: mesh`. |
| [Tên gọi](../../../models/name/SOURCE.md) | `pai-name` nhận ra “Hey Lamp”, “Lamp ơi” và “Lamp” đứng đầu câu. `name.onnx` có cùng định dạng với mô hình đang dùng. |
| [Phát hiện giọng nói](../../../models/speech/SOURCE.md) | `pai-eyes` đọc `silero_vad_16k_op15.onnx` (1.250.932 byte) với `PAI_EYES_SPEECH_OWN=on`. Có thể chỉ định tệp bằng `PAI_EYES_SPEECH_OWN_MODEL`. Bài kiểm thử trên máy tính tìm tệp trong `os/.cache/speech/`. |

[Chính sách](../../../models/policy/SOURCE.md). Từ `os/`, xuất dữ liệu khởi tạo
nhúng sẵn rồi kiểm tra SHA-256. Chọn đường dẫn chưa tồn tại. Lệnh này không huấn luyện mô hình.

```sh
cargo run --release -p pai-policy --bin pai-policy-fit --offline -- \
  --seed /tmp/lamp-policy-seed-new.json
shasum -a 256 /tmp/lamp-policy-seed-new.json
```

[YuNet](../../../models/training/npu-yunet/README.md). Thao tác `faces` của
`pai-npu` dùng YuNet. Ảnh cắt từ bản ghi do `pai-eyes-replay` tạo.
`run_print_check.sh` chạy `pai-npu print-check`. Trên đèn đã đổi tên, đặt
`LAMP_NPU_BIN=/opt/pai/npu/current/pai-npu`. Tên biến của tập lệnh vẫn giữ
nguyên. Đường dẫn mặc định và bước kiểm tra trạng thái dịch vụ dành cho bản cũ.

[Nhận diện người đang nói](../../../models/training/npu-yunet/asd/README.md).
`pai-npu` chạy `asd_visual` và `asd_audio`. `pai-eyes` chạy các lớp GRU và bộ
phân loại trên CPU, kiểm tra SHA-256 của `asd_head_f32.bin` (793.624 byte)
và từ chối tệp khác. Trong một giây, ít nhất một nửa trong 25 khung hình
phải có điểm lớn hơn 0,4 để được tính là đang nói.

## Công cụ đánh giá

[Đường đi của dữ liệu trong bài đo bộ nhớ](../../fixtures/memory-bench/README.md).
Từ `os/`, thay hai mã phiên bản bằng mã đầy đủ của mã nguồn và bản đăng ký.
Dùng thư mục kết quả mới. Bước này kiểm tra luồng dữ liệu và số lượng theo loại
câu hỏi, chưa chấm điểm câu trả lời (`scores: null`).

```sh
pai-memory-bench plumbing fixtures/memory-bench/development /tmp/new-plumbing-run none FULL_SOURCE_REVISION FULL_REGISTRATION_REVISION fixtures/memory-bench/recorded-answer.json
pai-memory-bench plumbing-card /tmp/new-plumbing-run
```

- [Chấm điểm hội thoại](../../tools/conversation-scorer/PLAN.md).
  `tests/fake_ops.py` mô phỏng phần của `pai-control` trong lúc chờ các thao tác
  của Ten. Kế hoạch là kiểm tra trên `pai-sim` trước khi thử trên một đèn thật.
- [Bộ đánh giá trải nghiệm](../../tools/experience-eval/kit-9199/README-FIRST.md).
  Giữ nguyên tên dịch vụ trong bản dựng đã ghim, mẫu nhật ký và tập lệnh cũ.
  Kiểm tra cục bộ hai bộ hẹn giờ thử nghiệm bằng
  `LAMP_SCHEDULE_TEST_BIN=/absolute/path/to/pai-schedule python3.12 -m unittest test_reminder_receipts`.
  Phép thử dùng kho dữ liệu, bus và socket tạm để kiểm tra việc dọn đúng mã
  hẹn giờ. Phép thử này không đo độ trễ trên thiết bị.
- [So sánh các lần chạy](../../tools/experience-eval/kit-9199/hillclimb.md).
  Hướng dẫn cũ dùng `lamp-voice`. Dịch vụ hiện tại là `pai-voice.service`.
- [Thử lỗi NPU](../../tools/npu-faults.md). Tên hiện tại là `pai-npu`,
  `pai-eyes` và `PAI_EYES_NPU`. **Không chạy tập lệnh cũ trên bản đã đổi tên**
  vì tập lệnh vẫn thao tác với các dịch vụ cũ.

## Ghi kết quả và tìm người phụ trách

[Quy tắc ghi kết quả](../../../.github/tools/coordination/README.md).
Trong 400 ký tự đầu của dòng `ROW` hoặc `lamp row for #N`, ghi tên máy
và bản dựng. Ví dụ, `lamp-c0a4` là tên máy còn `pai-body`, `pai-eyes` và
`pai-voice` là tên chương trình. Tên máy có bốn ký tự thập lục phân sau
`lamp-`, trong đó ít nhất một ký tự là chữ số. Ghi `build 13031`,
`installed 12987`, `on 13000` hoặc `build` kèm mã commit từ 7 đến 40 ký tự
thập lục phân. Đính kèm nhật ký trong khối mã có dòng không trống hoặc trích
dẫn một dòng có `lamp-`. Nếu thiếu dữ kiện, `rows.py` báo `row-incomplete`.

[Mẫu kiểm thử phần cứng](../../../team/builders/HARDWARE-TEMPLATE.md).
Giữ bản ghi do `pai-station` tạo cho mọi lần chạy, kể cả lần đạt. Ghi mã
thiết bị, phiên bản và lô phần cứng, commit, phiên bản bộ kiểm thử, trạm đo,
kết quả và số đo từng bước, thời điểm thao tác thủ công, sửa chữa và kiểm tra lại.

| Người phụ trách | Phạm vi sau khi đổi tên |
|---|---|
| [banana](../../../team/builders/banana.md) | Kiểm tra hai SDK, các bài kiểm thử và ví dụ trên đèn ảo `pai-sim`. |
| [fifth](../../../team/builders/fifth.md) | Kiểm tra trước khi phát hành trên `lamp-52e6`, hỗ trợ cập nhật OTA, phụ trách `pai-peek` và hướng nhìn về phía giọng nói. |
| [scholes](../../../team/builders/scholes.md) | Nhận diện người và khuôn mặt, khuôn mặt đang nói, NPU và các lượt quan sát qua đám mây của `pai-seen`. |
| [sim-1](../../../team/builders/sim-1.md) | Bản sao robot trong SDK, trang thử trên đèn thật và phần dùng chung với sim-2 trên `pai-sim`. |
| [sim-2](../../../team/builders/sim-2.md) | `pai-sim` trong `crates/sim`, tác vụ CI và các tập lệnh vẫn mang tên `tools/lamp-sim-*.sh`. |
| [sim-3](../../../team/builders/sim-3.md) | Biên dịch và kiểm thử `pai-sim` cùng bản sao robot trên macOS arm64, phối hợp với Ten về khả năng chạy `pai-body` trên macOS. |
| [sixth](../../../team/builders/sixth.md) | Nghe và chú ý với `pai-name`, `said_to_me`, `PAI_NAME_NEAR` và `SIGN_TIED`. Chỉ kiểm thử phần nhận diện khuôn mặt. |
| [skill-builder](../../../team/builders/skill-builder.md) | Tiếp nhận `pai-skills` từ fourteen, gồm chạy kỹ năng, điều kiện kích hoạt và dữ liệu kỹ năng đọc. |
| [ten](../../../team/builders/ten.md) | `pai-play`, thao tác `play_url` của `pai-control`, giới hạn và khuếch đại âm thanh trong `pai-voice` cùng phần loại tiếng vọng của chính đèn. |

[Mục tiêu về thị giác](../../../team/goals/Goals.md). Mục tiêu của `pai-eyes`
là trung vị không quá 20% một lõi CPU trong một giờ có người ngồi ở bàn trên
bản ổn định. Ít nhất 99,9% lượt đọc khuôn mặt phải ở trên NPU và kết quả đo
sự chú ý không được lệch quá một điểm so với bản trước trong cùng khoảng thời gian.
Xem bảng mục tiêu để biết số đo mới nhất.

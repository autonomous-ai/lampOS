# Kiểm tra tên bus trước khi CI chấp nhận thay đổi

Làm theo [hướng dẫn của công cụ](../../tools/bus-name-check/README.md) và chạy từ `os/`.

```sh
cargo test --locked --manifest-path tools/bus-name-check/Cargo.toml
cargo run --locked --release --manifest-path tools/bus-name-check/Cargo.toml -- .
```

Khi phân giải hằng số Rust, công cụ chỉ thêm tiền tố `pai_` một lần.
Ví dụ, tên mô-đun của `crates/pai-env` là `pai_env`.

Thêm `--inventory` sau thư mục gốc để in mọi giá trị đã phân giải và mọi đối số chưa phân giải. Lệnh thông thường in các trường hợp bị từ chối ngoài dự kiến và kết thúc với mã khác 0. Workflow `lampOS clippy` hiện có chạy công cụ độc lập trên máy chủ này, kiểm tra định dạng, Clippy nghiêm ngặt và các bài kiểm thử của nó trước khi kiểm tra workspace sản phẩm. Công cụ không phải dependency của sản phẩm và không mở bus, socket, bản ghi hay thiết bị.

Công cụ phân tích mọi tệp `.rs` dưới `crates`, bao gồm mã có điều kiện, kiểm thử và ví dụ. Công cụ biên dịch trực tiếp `crates/bus/src/name.rs`: bộ kiểm tra của runtime quyết định độ dài token, bộ ký tự, các thành phần topic dành riêng và tổng độ dài topic. Không có bản sao regex có thể lệch khỏi các quy tắc đó. Manifest và lock độc lập giữ các dependency của bộ phân tích ngoài workspace sản phẩm.

Công cụ kiểm tra `subscribe`, các biến thể publisher, các lời gọi có định danh `Bus`, và các hàm đọc topic (`latest`, `declaration`, `publishers`, `drops`, `subscribers`). Các API chuyển tiếp công khai đã biết gồm `Logger::start`, `NameIn::on_topic`, `NameIn::on_topic_as`, `NameIn::from_environment_as`, `LeaseReader::open`/`with_clock`, `LeaseWatch::open` và `BusEars::named`.

Bộ quét nhận biết literal (gồm chuỗi raw/escaped), hằng số từ binding từ vựng hoặc namespace chính xác, bí danh cục bộ và phép gán lại được hỗ trợ, mảng/tuple hữu hạn, `concat!`, `repeat` có giới hạn và một capture `format!` đơn giản. Bộ đếm atomic không dấu cung cấp giá trị 0 và giá trị thập phân tối đa, nên tiền tố 14 byte với `AtomicU64` vượt giới hạn tên 32 byte. Kiểm thử hồi quy tên tìm kiếm trong sản phẩm quét mã nguồn Skills thực tế và kiểm tra cả hai giá trị biên. Chỉ số mảng và trường tuple đã biết chọn phần tử thực tế; hình dạng không rõ hoặc đã mất vẫn chưa được phân giải. Tập giá trị scalar có thể xảy ra không được coi là mảng có thể đánh chỉ số. Module không kế thừa binding tên trần của module cha; import chưa được hỗ trợ được che để tránh dùng nhầm binding. Tác động của receiver và đối số được duyệt theo thứ tự đánh giá của Rust, và giá trị mỗi đối số được giữ trước các đối số sau. Phép gán thường giữ giá trị bên phải trước khi duyệt bên trái. Tác động lồng nhau, phép gán kết hợp không rõ và tên item trùng giữa các điều kiện cfg vẫn chưa phân giải. Tên chưa có binding không mượn tên trần hay tên kiểu ngắn giống nhau từ module khác; không suy đoán mở rộng macro hoặc phân giải import.

Đây là phép kiểm tra mã nguồn thận trọng, không phải kiểm tra kiểu Rust, mở rộng macro hay phân tích luồng dữ liệu tùy ý. Công cụ không chứng nhận các biểu thức chưa phân giải, chuỗi từ người dùng/CLI/gói skill, header replay, mọi wrapper, phép biến đổi qua nhiều block, toàn bộ cú pháp định dạng, độ dài đường dẫn socket hoặc quyền truy cập hệ thống tệp. Phần tổng hợp đếm riêng các đối số chưa phân giải, và `--inventory` in biểu thức nguồn của chúng. Kiểm tra bus tại runtime vẫn bắt buộc. Quét thành công có nghĩa là không có giá trị bị từ chối trong tập mã nguồn đã phân giải, không có nghĩa mọi lời gọi runtime có thể xảy ra đều thành công. Cuộc kiểm toán ngày 8 tháng 12 đã truy vết riêng các danh mục và nơi gọi trong sản phẩm chưa phân giải; xem [báo cáo kiểm toán](verification/bus-names-20261208.md).

Ngoại lệ có phạm vi hẹp: chỉ các tổ hợp đường dẫn/hàm/vai trò/giá trị chính xác của kiểm thử âm đã biết mới được báo là `EXPECTED_REFUSAL`. Hai tên Voice sai trước đây không được miễn trừ. USB `KernelLog::drops` trên receiver `records` trong `selftest/src/mic.rs` và việc tra cứu declaration của settings trên `catalog`/`self.catalog` trong `settings/src/model.rs` là các API đã biết không thuộc bus. Lời gọi hàm/closure không có định danh không được coi là phương thức Bus; thân hàm và các lời gọi lồng bên trong vẫn được quét. Cách dùng mới của những tên phương thức đó cần được rà soát kiểu/phạm vi; không miễn trừ toàn bộ crate hoặc tất cả kiểm thử.

Một tên mới không phân giải được không tự động được chứng minh là an toàn. Hãy rà soát nguồn của nó, bổ sung bộ phân giải có giới hạn hoặc kiểm thử hồi quy với bus thực khi phù hợp, và giữ đường xử lý lỗi runtime. Kiểm tra mã nguồn không chứng minh hành vi âm thanh, độ trễ tương tác, hiệu năng mục tiêu, danh tính bản cài đặt hay mức sẵn sàng của thiết bị.

## Bảo vệ tên nguồn trong CI

[Phần bổ sung trong tài liệu bus](../bus.md#source-name-ci-guard) mô tả kiểm tra bằng bộ kiểm tra thực của bus trong job clippy CI hiện có. Fixture âm đã biết được tách khỏi lỗi sản phẩm; biểu thức runtime chưa phân giải được báo riêng thay vì coi là tên đã được kiểm chứng. [Kiểm toán ngày 8 tháng 12](verification/bus-names-20261208.md) ghi nhận hai lỗi subscriber Voice do #9901 sửa và giới hạn bộ đếm của tên tìm kiếm Skills được sinh ra. Subscriber tìm kiếm dùng `skills_find_{n}`: tiền tố 12 byte cộng tối đa 20 chữ số của u64 vừa giới hạn token 32 byte.

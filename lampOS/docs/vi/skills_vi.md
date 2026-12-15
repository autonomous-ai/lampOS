

### Đường dẫn danh sách công cụ trên bus (`skills/tools`, #10709)

Khi khởi động với `--tools-dir DIR`, `lamp-skills` báo trên topic
`skills/tools` của bus đường dẫn tệp `DIR/tools.json` (chỉ đường dẫn, không
phải tệp, vì tệp có thể vượt giới hạn của bus). Giọng nói đọc công cụ của các
kỹ năng từ đường dẫn đó (`tools::skills_catalog`): chỉ một `tools.json` nằm
trong thư mục kỹ năng của giọng nói, không bao giờ một tệp khác hay một tệp ở
thư mục khác;
khi chưa có gì được báo (một `lamp-skills` cũ hơn topic này, trong một bản
phát hành), đọc `tools.json` của chính thư mục đó. Danh sách công cụ của
executive và của các dịch vụ vẫn ở thư mục riêng của chúng.

# Messages of the review document and federation model, and of the review commands, in
# Turkish. Identifiers match locales/en-US/arc-review.ftl.

arc-review-model-source-invalid = Model kaynağının başvurusu veya yerleşimi geçersiz.
arc-review-model-source-corrupt = Depolanmış bir model kaynak şeması, beyan ettiği şemayla uyuşmuyor; neden hata ayrıntılarında verilmiştir.

arc-review-cmd-document-exists = Belge zaten bir inceleme belgesi içeriyor; dosyayı yeni bir belgede açın.
arc-review-cmd-no-document = Belge bir inceleme belgesi içermiyor.
arc-review-cmd-source-unknown = Belgede bu tanımlayıcıya sahip bir model kaynak yok.
arc-review-cmd-name-invalid = Bir ad, yol veya Hub alanı boş, ya da başvuru ne bir yol ne de eksiksiz bir Hub sürümü.
arc-review-cmd-position-invalid = {$position} federasyonun bir konumu değil; ilk konum 0'dır.
arc-review-cmd-align-invalid = Nokta çiftleri hizalanamıyor: bir ile üç arasında sonlu nokta çifti gerekir ve bir tarafın noktalarının tümü çakışmamalıdır.
arc-review-cmd-align-tolerance = Nokta çiftlerinin en iyi hizalaması, {$tolerance} metre toleransını aşan bir artık bırakıyor; artıklar hata ayrıntılarındadır.
arc-review-cmd-refresh-failed = Bir kaynak dosya okunamadı; yol ve neden hata ayrıntılarında verilmiştir.
arc-review-cmd-param-invalid = Bir parametre, komutun kabul ettiği aralığın dışında; hata ayrıntıları adını verir.

arc-review-cmd-document-new-label = Yeni inceleme belgesi
arc-review-cmd-document-new-description = Yeni bir belgenin inceleme belgesi kökünü oluşturur: başlık, saklama kipi, proje taban noktası ve gösterim birimi; tek geri alınabilir adım.
arc-review-cmd-source-append-label = Model kaynak ekle
arc-review-cmd-source-append-description = Bir dosyayı veya Hub sürümünü, varsayılan birimi ve varsayılan yerleşimiyle federasyonun sonuna yeni bir model kaynak olarak ekler; tek geri alınabilir adım.
arc-review-cmd-source-replace-label = Model kaynağını değiştir
arc-review-cmd-source-replace-description = Bir model kaynağın dosyasını, kimliğini, yerleşimini ve konumunu koruyarak değiştirir ve kayıtlı içerik karmasını temizler; tek geri alınabilir adım.
arc-review-cmd-source-set-enabled-label = Model kaynak etkinliğini ayarla
arc-review-cmd-source-set-enabled-description = Bir model kaynağı etkinleştirir veya devre dışı bırakır; devre dışı bir kaynak federasyonda kalır ama yüklenmez ve gösterilmez. Tek geri alınabilir adım.
arc-review-cmd-source-remove-label = Model kaynağı kaldır
arc-review-cmd-source-remove-description = Bir model kaynağı federasyondan çıkarır ve girdisini siler; tek geri alınabilir adım.
arc-review-cmd-source-reorder-label = Model kaynağını yeniden sırala
arc-review-cmd-source-reorder-description = Bir model kaynağı federasyonda bir konuma taşır; model ağacı federasyon sırasını izler. Tek geri alınabilir adım.
arc-review-cmd-source-set-unit-label = Model kaynak birimini geçersiz kıl
arc-review-cmd-source-set-unit-description = Bir model kaynağın birim geçersiz kılmalarını ayarlar veya temizler ve yerleşimini yeniden ölçekler; null birim geçersiz kılmayı temizler. Tek geri alınabilir adım.
arc-review-cmd-source-align-label = Nokta çiftleriyle hizala
arc-review-cmd-source-align-description = Bir ile üç karşılıklı nokta çiftine en iyi uyan katı dönüşümü çözer ve kaynağın yerleşimine uygular; artığı toleransı aşan hizalamayı reddeder.
arc-review-cmd-refresh-label = Federasyonu yenile
arc-review-cmd-refresh-description = Her bağlı kaynağın içerik karmasını kayıtlı olanla karşılaştırır, değişen kaynakların karmalarını kaydeder ve kaynak başına yenileme raporunu döndürür; tek geri alınabilir adım.
arc-review-cmd-refresh-progress = Model kaynaklar yenileniyor

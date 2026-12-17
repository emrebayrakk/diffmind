//! Translation of backend messages (errors, job logs, skip reasons, coverage notes, progress)
//! for display in the UI.
//!
//! Messages are created in English everywhere in the core and stored that way. They are
//! translated only when they leave Rust (IPC results, events), so stored history follows the
//! *current* language too. Each pattern is an English message with `{}` placeholders; the
//! captured parts are translated recursively (e.g. "Invalid input: {}" wraps "prompt name is
//! required"). Text from external services (GitHub/GitLab/AI error bodies) is passed through.

use super::Lang;
use once_cell::sync::Lazy;
use regex::Regex;

/// (English pattern, Turkish template). Placeholders: `{}` in the pattern, `{0}`, `{1}`… in the
/// template. Order matters only when patterns overlap: the first full match wins.
pub const PATTERNS: &[(&str, &str)] = &[
    // ── AppError variants (error.rs) ──
    ("Not found: {}", "Bulunamadı: {0}"),
    ("Invalid input: {}", "Geçersiz giriş: {0}"),
    ("Authentication failed: {}", "Kimlik doğrulama başarısız: {0}"),
    ("Permission denied: {}", "Erişim reddedildi: {0}"),
    ("Rate limited by {}; retry after {}s", "{0} istek sınırına ulaşıldı; {1} sn sonra yeniden deneyin"),
    ("Remote service error ({}): {}", "Uzak servis hatası ({0}): {1}"),
    ("Network error: {}", "Ağ hatası: {0}"),
    ("AI provider error: {}", "Yapay zekâ sağlayıcı hatası: {0}"),
    ("AI response could not be parsed: {}", "Yapay zekâ yanıtı ayrıştırılamadı: {0}"),
    ("Process error: {}", "İşlem hatası: {0}"),
    ("Operation timed out after {}s", "İşlem {0} sn sonra zaman aşımına uğradı"),
    ("Operation cancelled", "İşlem iptal edildi"),
    ("Privacy policy blocked this operation: {}", "Gizlilik politikası bu işlemi engelledi: {0}"),
    ("Credential store error: {}", "Kimlik deposu hatası: {0}"),
    ("Database error: {}", "Veritabanı hatası: {0}"),
    ("Git error: {}", "Git hatası: {0}"),
    ("Stale request: {}", "Eskimiş istek: {0}"),
    ("I/O: {}", "G/Ç: {0}"),
    ("JSON: {}", "JSON: {0}"),
    // ── Hosting / HTTP ──
    ("server error", "sunucu hatası"),
    ("request failed", "istek başarısız"),
    ("timeout", "zaman aşımı"),
    ("local projects have no hosting adapter", "yerel projelerin barındırma bağdaştırıcısı yoktur"),
    ("local projects have no connection", "yerel projelerin bağlantısı yoktur"),
    ("local projects have no pull requests", "yerel projelerde pull request yoktur"),
    ("invalid server URL: {}", "geçersiz sunucu URL’si: {0}"),
    ("server URL must use http or https", "sunucu URL’si http veya https kullanmalıdır"),
    ("access token is required", "erişim token’ı gereklidir"),
    ("no credential stored for {}; add one in Settings", "{0} için kayıtlı kimlik bilgisi yok; Ayarlar’dan ekleyin"),
    ("connection \"{}\"", "\"{0}\" bağlantısı"),
    ("secret must not be empty", "gizli değer boş olamaz"),
    ("PR #{} head moved from {} to {}; re-run the review before publishing", "PR #{0} head’i {1} → {2} olarak değişti; yayınlamadan önce incelemeyi yeniden çalıştırın"),
    ("MR !{} has new commits; re-run the review before publishing", "MR !{0} yeni commit’ler içeriyor; yayınlamadan önce incelemeyi yeniden çalıştırın"),
    ("MR !{} latest diff version does not match the reviewed head", "MR !{0} için en son diff sürümü incelenen head ile eşleşmiyor"),
    ("unknown platform {}", "bilinmeyen platform {0}"),
    // ── AI providers ──
    ("no model selected for {}", "{0} için model seçilmedi"),
    ("endpoint missing", "uç nokta eksik"),
    ("{}: response had no message content", "{0}: yanıtta mesaj içeriği yok"),
    ("Anthropic response contained no text", "Anthropic yanıtı metin içermiyor"),
    ("Gemini returned no text {}", "Gemini metin döndürmedi {0}"),
    ("Anthropic API key missing", "Anthropic API anahtarı eksik"),
    ("Gemini API key missing", "Gemini API anahtarı eksik"),
    ("custom CLI is not configured", "özel CLI yapılandırılmamış"),
    ("not a CLI provider", "CLI sağlayıcısı değil"),
    ("Claude Code returned non-JSON output: {}", "Claude Code JSON olmayan çıktı döndürdü: {0}"),
    ("Gemini CLI returned non-JSON output: {}", "Gemini CLI JSON olmayan çıktı döndürdü: {0}"),
    ("custom CLI did not return JSON", "özel CLI JSON döndürmedi"),
    ("The executable was not found on PATH. Install it or set the executable path.", "Çalıştırılabilir dosya PATH üzerinde bulunamadı. Kurun veya dosya yolunu belirtin."),
    ("{} was not found on PATH. Install it or set the executable path.", "{0} PATH üzerinde bulunamadı. Kurun veya çalıştırılabilir dosya yolunu belirtin."),
    ("auth method: {}", "oturum yöntemi: {0}"),
    ("could not query auth status: {}", "oturum durumu sorgulanamadı: {0}"),
    ("could not query login status: {}", "giriş durumu sorgulanamadı: {0}"),
    ("no auth status command configured", "oturum durumu komutu yapılandırılmamış"),
    ("no documented status command; verified on first review", "belgelenmiş durum komutu yok; ilk incelemede doğrulanır"),
    ("Custom CLI: DiffMind cannot verify where it sends data or whether it is read-only.", "Özel CLI: DiffMind verilerin nereye gönderildiğini veya CLI’ın salt okunur olup olmadığını doğrulayamaz."),
    ("This CLI runs locally but sends the review prompt (including code) to its remote model provider.", "Bu CLI yerel çalışır ancak inceleme promptunu (kod dahil) uzak model sağlayıcısına gönderir."),
    ("{} executable not found", "{0} çalıştırılabilir dosyası bulunamadı"),
    ("{} is not authenticated: {}", "{0} oturumu açık değil: {1}"),
    ("{} exited with {}: {}", "{0} {1} koduyla sonlandı: {2}"),
    ("{} produced too much output", "{0} çok fazla çıktı üretti"),
    ("{} returned an empty response", "{0} boş yanıt döndürdü"),
    ("Ollama is not reachable at {}: {}", "Ollama {0} adresinde erişilemiyor: {1}"),
    ("no Ollama model selected", "Ollama modeli seçilmedi"),
    ("Ollama returned an empty response", "Ollama boş yanıt döndürdü"),
    // ── Process manager ──
    ("invalid environment variable name: {}", "geçersiz ortam değişkeni adı: {0}"),
    ("environment variable {} is not allowed", "{0} ortam değişkenine izin verilmiyor"),
    ("failed to start {}: {}", "{0} başlatılamadı: {1}"),
    ("cannot create workspace: {}", "çalışma alanı oluşturulamadı: {0}"),
    // ── Privacy ──
    ("Strict Local Inference Mode is on; provider \"{}\" is not a verified local endpoint", "Katı Yerel Çıkarım Modu açık; \"{0}\" sağlayıcısı doğrulanmış yerel bir uç nokta değil"),
    ("Provider \"{}\" sends code context to a remote service. Grant consent for it in AI Management before reviewing.", "\"{0}\" sağlayıcısı kod bağlamını uzak bir servise gönderir. İncelemeden önce Yapay zekâ yönetimi’nden izin verin."),
    ("Custom CLI \"{}\" requires explicit approval (it cannot be verified as read-only or local)", "\"{0}\" özel CLI’ı açık onay gerektirir (salt okunur veya yerel olduğu doğrulanamaz)"),
    ("AI provider \"{}\" is disabled", "\"{0}\" yapay zekâ sağlayıcısı devre dışı"),
    ("no AI provider configured — add one in AI Management", "yapılandırılmış yapay zekâ sağlayıcısı yok — Yapay zekâ yönetimi’nden ekleyin"),
    ("no AI provider configured for this review", "bu inceleme için yapay zekâ sağlayıcısı yapılandırılmamış"),
    // ── Validation of settings / inputs ──
    ("polling interval must be between 1 and 1440 minutes", "yoklama aralığı 1 ile 1440 dakika arasında olmalıdır"),
    ("minimum confidence must be between 0 and 1", "en düşük güven 0 ile 1 arasında olmalıdır"),
    ("automatic publishing requires explicit acknowledgement in the project's publishing settings", "otomatik yayınlama, projenin yayınlama ayarlarında açık onay gerektirir"),
    ("max concurrent reviews must be at least 1", "en fazla eşzamanlı inceleme en az 1 olmalıdır"),
    ("prompt name is required", "prompt adı gereklidir"),
    ("prompt content is required", "prompt içeriği gereklidir"),
    ("prompt content is too long (max 100k characters)", "prompt içeriği çok uzun (en fazla 100 bin karakter)"),
    ("built-in prompts cannot be edited; duplicate it to customize", "yerleşik promptlar düzenlenemez; özelleştirmek için çoğaltın"),
    ("built-in prompts cannot be deleted (disable it instead)", "yerleşik promptlar silinemez (bunun yerine devre dışı bırakın)"),
    ("profile name is required", "profil adı gereklidir"),
    ("provider name is required", "sağlayıcı adı gereklidir"),
    ("invalid endpoint URL: {}", "geçersiz uç nokta URL’si: {0}"),
    ("an endpoint URL is required for this provider", "bu sağlayıcı için uç nokta URL’si gereklidir"),
    ("custom CLI configuration is required", "özel CLI yapılandırması gereklidir"),
    ("executable path is required", "çalıştırılabilir dosya yolu gereklidir"),
    ("input strategy must be stdin or file", "girdi yöntemi stdin veya file olmalıdır"),
    ("invalid header name: {}", "geçersiz başlık adı: {0}"),
    ("an API key is required for this provider", "bu sağlayıcı için API anahtarı gereklidir"),
    ("provider kind cannot be changed; create a new provider", "sağlayıcı türü değiştirilemez; yeni bir sağlayıcı oluşturun"),
    ("unknown provider kind {}", "bilinmeyen sağlayıcı türü {0}"),
    ("global concurrency must be between 1 and 16", "genel eşzamanlılık 1 ile 16 arasında olmalıdır"),
    ("not a DiffMind export: {}", "DiffMind dışa aktarımı değil: {0}"),
    ("not a DiffMind prompt export", "DiffMind prompt dışa aktarımı değil"),
    ("unsupported export format", "desteklenmeyen dışa aktarma biçimi"),
    ("type DELETE to confirm", "onaylamak için DELETE yazın"),
    ("invalid JSON: {}", "geçersiz JSON: {0}"),
    ("corrupt request snapshot", "bozuk istek kaydı"),
    // ── Reviews, findings, publishing ──
    ("a published finding cannot change status", "yayınlanmış bir bulgunun durumu değiştirilemez"),
    ("findings are marked published only by the publishing service", "bulgular yalnızca yayınlama servisi tarafından yayınlandı olarak işaretlenir"),
    ("this review is not attached to a pull/merge request", "bu inceleme bir pull/merge request’e bağlı değil"),
    ("review has no head SHA", "incelemenin head SHA bilgisi yok"),
    ("review is still running", "inceleme hâlâ çalışıyor"),
    ("review has no project", "incelemenin projesi yok"),
    ("no publishable findings selected", "yayınlanabilir bulgu seçilmedi"),
    ("local reviews cannot be published", "yerel incelemeler yayınlanamaz"),
    ("manual publishing policy", "elle yayınlama politikası"),
    ("status is {}", "durum: {0}"),
    ("already reported for an earlier commit", "önceki bir commit için zaten raporlandı"),
    ("not actionable", "uygulanabilir değil"),
    ("{} findings require approval", "{0} bulgular onay gerektirir"),
    ("{} findings are not published", "{0} bulgular yayınlanmaz"),
    ("severity {} not allowed for auto-publish", "{0} önem derecesi otomatik yayın için izinli değil"),
    ("confidence {} below {}", "güven {0}, {1} eşiğinin altında"),
    ("no valid inline diff position", "geçerli bir satır içi diff konumu yok"),
    ("evidence could not be verified in the diff", "kanıt diff içinde doğrulanamadı"),
    ("model output invalid after {} repair attempts: {}", "model çıktısı {0} onarım denemesinden sonra hâlâ geçersiz: {1}"),
    ("all AI providers failed — {}", "tüm yapay zekâ sağlayıcıları başarısız oldu — {0}"),
    ("no JSON object found in response", "yanıtta JSON nesnesi bulunamadı"),
    ("top-level value is not an object", "en üst düzey değer bir nesne değil"),
    ("missing \"findings\" array", "\"findings\" dizisi eksik"),
    ("\"findings\" is not an array", "\"findings\" bir dizi değil"),
    ("missing \"summary\"", "\"summary\" eksik"),
    ("model returned {} findings; only the first {} were considered", "model {0} bulgu döndürdü; yalnızca ilk {1} dikkate alındı"),
    ("finding #{} is not an object", "#{0} numaralı bulgu bir nesne değil"),
    ("finding #{} is missing required fields ({})", "#{0} numaralı bulguda zorunlu alanlar eksik ({1})"),
    ("finding #{} has an invalid confidence; set to 0.5", "#{0} numaralı bulgunun güven değeri geçersiz; 0,5 yapıldı"),
    ("{}: {} finding(s) discarded by validation (invalid file/line, thresholds)", "{0}: {1} bulgu doğrulamada elendi (geçersiz dosya/satır, eşikler)"),
    ("Partial review: some files were not analyzed (see file coverage).", "Kısmi inceleme: bazı dosyalar analiz edilmedi (dosya kapsamına bakın)."),
    ("No reviewable files after applying file filters.", "Dosya filtreleri uygulandıktan sonra incelenecek dosya kalmadı."),
    ("All changed files were excluded by filters, binary, or not provided by the hosting platform.", "Değişen tüm dosyalar filtrelerle hariç tutuldu, ikili dosya ya da barındırma platformu tarafından sağlanmadı."),
    ("cancelled", "iptal edildi"),
    // ── Line mapping (unmapped reasons) ──
    ("binary file", "ikili dosya"),
    ("diff content not available for this file", "bu dosya için diff içeriği mevcut değil"),
    ("file was deleted; new-side lines do not exist", "dosya silindi; yeni taraf satırları yok"),
    ("file was added; old-side lines do not exist", "dosya eklendi; eski taraf satırları yok"),
    ("no line number provided", "satır numarası verilmedi"),
    ("line 0 is not a valid line", "0 geçerli bir satır değil"),
    ("line {} (new) is not part of the changed hunks", "{0}. satır (yeni) değişen bölümlerin içinde değil"),
    ("line {} (old) is not part of the changed hunks", "{0}. satır (eski) değişen bölümlerin içinde değil"),
    ("file not in diff", "dosya diff içinde değil"),
    // ── File coverage reasons ──
    ("excluded: {}", "hariç: {0}"),
    ("not matched by include patterns", "dahil etme kalıplarıyla eşleşmedi"),
    ("matched project exclude pattern", "projenin hariç tutma kalıbıyla eşleşti"),
    ("generated, vendored or lock file (default exclusion)", "üretilmiş, vendor veya kilit dosyası (varsayılan hariç tutma)"),
    ("diff not provided by hosting platform (too large)", "diff barındırma platformu tarafından sağlanmadı (çok büyük)"),
    ("a single hunk exceeds the model context budget", "tek bir diff bölümü model bağlam bütçesini aşıyor"),
    ("exceeded the maximum number of chunks per review", "inceleme başına en fazla parça sayısı aşıldı"),
    ("only {} of {} parts analyzed (chunk limit)", "{1} parçadan yalnızca {0} tanesi analiz edildi (parça sınırı)"),
    ("{} failed: {}", "{0} başarısız: {1}"),
    ("not analyzed", "analiz edilmedi"),
    ("unchanged since last review", "son incelemeden beri değişmedi"),
    ("no source for project tree", "proje dosya ağacı için kaynak yok"),
    // ── Dynamic effort reasons ──
    ("set in project settings", "proje ayarlarında belirlendi"),
    ("only documentation, style or lock files changed ({} lines)", "yalnızca doküman, stil veya kilit dosyaları değişti ({0} satır)"),
    ("risky change: risk score {} in {} changed lines", "riskli değişiklik: {1} değişen satırda risk puanı {0}"),
    ("small change without risk signals ({} lines)", "risk işareti olmayan küçük değişiklik ({0} satır)"),
    ("{} changed lines, risk score {}", "{0} değişen satır, risk puanı {1}"),
    ("previously rejected by the team", "ekip tarafından daha önce reddedildi"),
    // ── Automation rules (skip reasons) ──
    ("request is not open", "istek açık değil"),
    ("draft requests are ignored", "taslak istekler yok sayılıyor"),
    ("author {} is a bot", "{0} yazarı bir bot"),
    ("author {} is ignored", "{0} yazarı yok sayılıyor"),
    ("label \"{}\" is ignored", "\"{0}\" etiketi yok sayılıyor"),
    ("required labels missing ({})", "gerekli etiketler eksik ({0})"),
    ("target branch {} is not allowed", "{0} hedef dalına izin verilmiyor"),
    ("target branch {} is excluded", "{0} hedef dalı hariç tutuldu"),
    ("source branch {} is excluded", "{0} kaynak dalı hariç tutuldu"),
    ("only {} changed lines (minimum {})", "yalnızca {0} satır değişti (en az {1})"),
    ("{} changed lines exceeds maximum {}", "{0} değişen satır en fazla {1} sınırını aşıyor"),
    ("#{}: automatic re-review disabled", "#{0}: otomatik yeniden inceleme kapalı"),
    ("#{}: {}", "#{0}: {1}"),
    // ── Automation jobs (logs, failure reasons) ──
    ("project has no hosting connection", "projenin barındırma bağlantısı yok"),
    ("project is not a local repository", "proje yerel bir depo değil"),
    ("local projects are not polled", "yerel projeler yoklanmaz"),
    ("local projects cannot be queued", "yerel projeler kuyruğa alınamaz"),
    ("only failed, cancelled or skipped jobs can be retried", "yalnızca başarısız, iptal edilmiş veya atlanmış işler yeniden denenebilir"),
    ("job already finished", "iş zaten tamamlandı"),
    ("superseded by a newer commit", "daha yeni bir commit ile geçersiz kaldı"),
    ("cancelled by user", "kullanıcı tarafından iptal edildi"),
    ("Application restarted during publishing; manual approval required", "Yayınlama sırasında uygulama yeniden başlatıldı; elle onay gerekli"),
    ("Fetching #{} from {}", "#{0} {1} üzerinden alınıyor"),
    ("Prepared {} files, {} changed lines", "{0} dosya hazırlandı, {1} satır değişti"),
    ("Running AI review", "Yapay zekâ incelemesi çalışıyor"),
    ("{} validated findings", "{0} doğrulanmış bulgu"),
    ("Auto-publishing {} findings", "{0} bulgu otomatik yayınlanıyor"),
    ("Posted a clean review result", "Sorun bulunmadığına dair inceleme sonucu yayınlandı"),
    ("Published {} comments ({} failed, {} duplicates skipped)", "{0} yorum yayınlandı ({1} başarısız, {2} tekrar atlandı)"),
    ("Publishing failed: {}", "Yayınlama başarısız: {0}"),
    ("Skipped: {}", "Atlandı: {0}"),
    ("Queued by trigger '{}' for head {}", "'{0}' tetikleyicisiyle {1} head’i için kuyruğa alındı"),
    // ── Review progress ──
    ("Review started", "İnceleme başladı"),
    ("Reviewing {} files with {} agent(s)", "{0} dosya {1} ajan ile inceleniyor"),
    ("{}: analyzing chunk {}/{} ({} files)", "{0}: parça {1}/{2} analiz ediliyor ({3} dosya)"),
    ("Local changes: {} → {}", "Yerel değişiklikler: {0} → {1}"),
    // ── Trigger names used inside messages ──
    ("opened", "açıldı"),
    ("reopened", "yeniden açıldı"),
    ("new_commits", "yeni commit’ler"),
    ("ready_for_review", "incelemeye hazır"),
    ("label_added", "etiket eklendi"),
    ("target_branch_changed", "hedef dal değişti"),
    ("manual", "elle"),
    // ── Tray menu ──
    ("Open DiffMind", "DiffMind’ı aç"),
    ("Pause automation", "Otomasyonu duraklat"),
    ("Resume automation", "Otomasyonu sürdür"),
    ("Quit DiffMind (stops automation)", "DiffMind’dan çık (otomasyonu durdurur)"),
    ("DiffMind — local automation running", "DiffMind — yerel otomasyon çalışıyor"),
    // ── Connection status values ──
    ("connected", "bağlı"),
    ("untested", "test edilmedi"),
    ("error: {}", "hata: {0}"),
    ("auth", "kimlik doğrulama"),
    ("network", "ağ"),
    ("forbidden", "erişim reddedildi"),
    ("not_found", "bulunamadı"),
    ("remote", "uzak servis"),
    ("rate_limited", "istek sınırı"),
    ("not a Git repository: {}", "Git deposu değil: {0}"),
    ("Claude Code: {}", "Claude Code: {0}"),
    ("Gemini CLI: {}", "Gemini CLI: {0}"),
    // ── Not-found subjects (generic; keep last) ──
    ("record", "kayıt"),
    ("connection {}", "bağlantı {0}"),
    ("project {}", "proje {0}"),
    ("prompt {}", "prompt {0}"),
    ("AI provider {}", "yapay zekâ sağlayıcısı {0}"),
    ("review profile {}", "inceleme profili {0}"),
    ("review {}", "inceleme {0}"),
    ("finding {}", "bulgu {0}"),
    ("job {}", "iş {0}"),
    ("request #{}", "istek #{0}"),
];

struct Compiled {
    re: Regex,
    template: &'static str,
}

static COMPILED: Lazy<Vec<Compiled>> = Lazy::new(|| {
    PATTERNS
        .iter()
        .map(|(en, tr)| {
            let mut re = String::from("(?s)^");
            for (i, part) in en.split("{}").enumerate() {
                if i > 0 {
                    // A leading placeholder is a name (provider, author…), never a "prefix: message".
                    re.push_str(if i == 1 && en.starts_with("{}") { "([^:]+?)" } else { "(.+?)" });
                }
                re.push_str(&regex::escape(part));
            }
            re.push('$');
            Compiled { re: Regex::new(&re).expect("valid message pattern"), template: tr }
        })
        .collect()
});

fn translate(text: &str, depth: u8) -> String {
    if depth > 4 || text.is_empty() {
        return text.to_string();
    }
    for c in COMPILED.iter() {
        if let Some(caps) = c.re.captures(text) {
            let mut out = c.template.to_string();
            for i in 1..caps.len() {
                let inner = translate(caps.get(i).map(|m| m.as_str()).unwrap_or(""), depth + 1);
                out = out.replace(&format!("{{{}}}", i - 1), &inner);
            }
            return out;
        }
    }
    // "<who>: <message>" (e.g. provider name + error): keep the prefix, translate the rest.
    if let Some((who, rest)) = text.split_once(": ") {
        let t = translate(rest, depth + 1);
        if t != rest {
            return format!("{who}: {t}");
        }
    }
    text.to_string()
}

/// Translate a backend message into `lang`. Unknown text (e.g. remote error bodies) is unchanged.
pub fn localize(text: &str, lang: Lang) -> String {
    match lang {
        Lang::En => text.to_string(),
        Lang::Tr => translate(text, 0),
    }
}

/// Whether a Turkish pattern exists for this English message.
pub fn has_translation(text: &str) -> bool {
    COMPILED.iter().any(|c| c.re.is_match(text))
}

/// Translate into the current UI language.
pub fn localize_current(text: &str) -> String {
    localize(text, super::current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_patterns_compile_and_have_matching_placeholders() {
        for (en, tr) in PATTERNS {
            let n = en.matches("{}").count();
            for i in 0..n {
                assert!(tr.contains(&format!("{{{i}}}")), "template for {en:?} lacks {{{i}}}");
            }
            assert!(!tr.contains(&format!("{{{n}}}")), "template for {en:?} has extra placeholder");
        }
        assert_eq!(COMPILED.len(), PATTERNS.len());
    }

    #[test]
    fn translates_nested_errors() {
        let e = crate::AppError::Invalid("prompt name is required".into());
        assert_eq!(localize(&e.to_string(), Lang::Tr), "Geçersiz giriş: prompt adı gereklidir");
        let e = crate::AppError::Privacy("Provider \"OpenAI\" sends code context to a remote service. Grant consent for it in AI Management before reviewing.".into());
        assert!(localize(&e.to_string(), Lang::Tr).starts_with("Gizlilik politikası bu işlemi engelledi: \"OpenAI\" sağlayıcısı"));
        assert_eq!(localize("excluded: binary file", Lang::Tr), "hariç: ikili dosya");
        assert_eq!(localize("Skipped: author dependabot is a bot", Lang::Tr), "Atlandı: dependabot yazarı bir bot");
        assert_eq!(localize("Queued by trigger 'new_commits' for head abc123", Lang::Tr), "'yeni commit’ler' tetikleyicisiyle abc123 head’i için kuyruğa alındı");
        assert_eq!(localize("Operation timed out after 30s", Lang::Tr), "İşlem 30 sn sonra zaman aşımına uğradı");
    }

    #[test]
    fn errors_sent_to_ui_are_turkish_by_default() {
        // The UI receives AppError through Serialize: kind stays stable, message is localized.
        let e = crate::AppError::Stale("PR #7 head moved from abc to def; re-run the review before publishing".into());
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["kind"], "stale");
        assert_eq!(v["message"], "Eskimiş istek: PR #7 head’i abc → def olarak değişti; yayınlamadan önce incelemeyi yeniden çalıştırın");
        let v = serde_json::to_value(crate::AppError::Cancelled).unwrap();
        assert_eq!(v["message"], "İşlem iptal edildi");
    }

    #[test]
    fn localizes_stored_execution_and_job_texts() {
        use crate::models::*;
        let mut job = AutomationJob {
            id: "j".into(), project_id: "p".into(), project_name: None, platform: Platform::Github, request_id: "r".into(), request_number: 1,
            request_title: None, head_sha: "h".into(), base_sha: None, trigger: "opened".into(), profile_id: None, provider_id: None, model: None,
            prompt_version: None, fingerprint: "f".into(), status: JobStatus::Failed, priority: 0, created_at: String::new(), started_at: None,
            completed_at: None, failure_reason: Some("Operation timed out after 600s".into()), execution_id: None,
            logs: vec![JobLogEntry { ts: String::new(), level: "info".into(), message: "Prepared 3 files, 40 changed lines".into() }],
        };
        crate::i18n::localize_job(&mut job);
        assert_eq!(job.failure_reason.as_deref(), Some("İşlem 600 sn sonra zaman aşımına uğradı"));
        assert_eq!(job.logs[0].message, "3 dosya hazırlandı, 40 satır değişti");
        assert_eq!(crate::i18n::localize_current("Ollama: AI provider error: Ollama returned an empty response"), "Ollama: Yapay zekâ sağlayıcı hatası: Ollama boş yanıt döndürdü");
    }

    #[test]
    fn unknown_and_english_pass_through() {
        assert_eq!(localize("GitHub: Bad credentials", Lang::Tr), "GitHub: Bad credentials");
        assert_eq!(localize("Not found: project 1", Lang::En), "Not found: project 1");
        assert_eq!(localize("Authentication failed: GitHub: Bad credentials", Lang::Tr), "Kimlik doğrulama başarısız: GitHub: Bad credentials");
    }

    /// Every static message literal in the core/app sources must have a Turkish translation.
    #[test]
    fn every_backend_message_is_translated() {
        let roots = [concat!(env!("CARGO_MANIFEST_DIR"), "/src"), concat!(env!("CARGO_MANIFEST_DIR"), "/../../src")];
        let ctor = Regex::new(r#"AppError::(?:NotFound|Invalid|Auth|Forbidden|Network|Ai|AiOutput|Process|Privacy|Vault|Git|Stale|Other)\((?:format!\()?"((?:[^"\\]|\\.)*)""#).unwrap();
        let logs = Regex::new(r#"(?:jobs::log\([^;]*?"(?:info|error|warn)",\s*&?(?:format!\()?|stage\(s, job, JobStatus::\w+,\s*&?(?:format!\()?|JobStatus::\w+, Some\(|reason: |Exclude\(|Unmappable\(|skipped\.push\(format!\(|limitations\.push\(format!\(|unanalyzed\.push\(\(path, |progress\(format!\()"((?:[^"\\]|\\.)*)""#).unwrap();
        let placeholder = Regex::new(r"\{[^}]*\}").unwrap();
        let mut missing = vec![];
        let mut checked = 0;
        let mut stack: Vec<std::path::PathBuf> = roots.iter().map(std::path::PathBuf::from).collect();
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("rs") || p.ends_with("messages.rs") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap();
                let src = src.split("#[cfg(test)]").next().unwrap();
                for re in [&ctor, &logs] {
                    for c in re.captures_iter(src) {
                        let lit = c[1].replace("\\\"", "\"");
                        if !lit.chars().any(|ch| ch.is_ascii_alphabetic()) || lit.starts_with('{') && lit.ends_with('}') {
                            continue;
                        }
                        let sample = placeholder.replace_all(&lit, "X").to_string();
                        checked += 1;
                        if !has_translation(&sample) {
                            missing.push(format!("{}: {lit}", p.file_name().unwrap().to_string_lossy()));
                        }
                    }
                }
            }
        }
        assert!(checked > 80, "scanner found too few messages ({checked})");
        assert!(missing.is_empty(), "untranslated backend messages:\n{}", missing.join("\n"));
    }
}

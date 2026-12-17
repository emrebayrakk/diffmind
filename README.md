<div align="center">

<img src="public/logo.svg" width="88" alt="DiffMind logo" />

# DiffMind

**GitHub ve GitLab için yerel çalışan yapay zekâ destekli kod inceleme uygulaması**<br/>
**Local-first, AI-powered code review for GitHub pull requests and GitLab merge requests**

[![Release](https://img.shields.io/github/v/release/emrebayrakk/diffmind?label=release)](https://github.com/emrebayrakk/diffmind/releases)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational)
![Stack](https://img.shields.io/badge/Tauri%202-Rust%20%2B%20React-7cf2c4)

[🇹🇷 Türkçe](#-türkçe) · [🇬🇧 English](#-english)

<img src="docs/screenshots/review-tr.png" alt="DiffMind review workspace" width="100%" />

</div>

---

## 🇹🇷 Türkçe

DiffMind bilgisayarınızda çalışan bir masaüstü uygulamasıdır. Sunucusu, hesabı ve telemetrisi yoktur. Kendi GitHub/GitLab hesaplarınızı ve yapay zekâ araçlarınızı bağlarsınız:

- **CLI ajanları:** Claude Code, Gemini CLI, Codex CLI
- **API'ler:** OpenAI, Anthropic, Gemini, OpenAI uyumlu API'ler
- **Yerel modeller:** Ollama, LM Studio

Ardından her depo için incelemelerin nasıl yapılacağını ve yorumların nasıl yayınlanacağını ayrı ayrı belirlersiniz.

### Ekran görüntüleri

| Kontrol paneli | Açık tema |
|---|---|
| <img src="docs/screenshots/dashboard-tr.png" alt="Kontrol paneli" /> | <img src="docs/screenshots/dashboard-light-tr.png" alt="Açık tema" /> |
| **İnceleme çalışma alanı** — bulgular doğru diff satırlarında | **Pull request'ler** |
| <img src="docs/screenshots/review-tr.png" alt="İnceleme" /> | <img src="docs/screenshots/pull-requests-tr.png" alt="Pull request'ler" /> |
| **Otomasyon merkezi** | **Yapay zekâ yönetimi** |
| <img src="docs/screenshots/automation-tr.png" alt="Otomasyon" /> | <img src="docs/screenshots/ai-tr.png" alt="Yapay zekâ" /> |
| **Proje yapılandırması** | **Gizlilik** |
| <img src="docs/screenshots/project-tr.png" alt="Proje" /> | <img src="docs/screenshots/privacy-tr.png" alt="Gizlilik" /> |

> Ekran görüntüleri, gerçek bir test PR'ının ([#1](https://github.com/emrebayrakk/diffmind/pull/1)) Claude Code incelemesiyle ve birkaç örnek projeyle hazırlanmış demo verisi kullanır.

### Özellikler

- **GitHub ve GitLab:**
  - GitHub.com, GitHub Enterprise Server, GitLab.com ve kendi barındırdığınız GitLab desteklenir.
  - Token'lar yalnızca işletim sisteminin kimlik deposunda tutulur (Windows Kimlik Bilgileri Yöneticisi, macOS Keychain, Secret Service).
- **Proje bazlı yapılandırma:** her depo kendi sağlayıcısını, modelini, promptunu, inceleme profilini, dosya ve dal kurallarını, otomasyonunu ve yayınlama politikasını kullanır.
- **Güvenilir satır eşleme:**
  - Yapay zekânın verdiği satır numaraları Rust'taki diff ayrıştırıcısıyla doğrulanır.
  - Satır içi yorumlar yalnızca geçerli diff konumlarına gönderilir; eşlenemeyen bulgular genel yorum olur.
- **Yerel otomasyon:** yoklama (polling), olay algılama (yeni PR/MR, yeni commit, incelemeye hazır…), kalıcı iş kuyruğu, tekrar önleme, yeniden deneme. Uygulama sistem tepsisindeyken de çalışır.
- **Çoklu model incelemesi:** aynı PR birden fazla modelle incelenir, bulgular birleştirilir, modellerin uzlaşması gösterilir.
- **Yerel depo incelemesi:** commit edilmemiş, stage'lenmiş, tek commit veya dal karşılaştırması; yerel modelle tamamen çevrimdışı.
- **Gizlilik modları:**
  - *Katı Yerel Çıkarım* modunda yalnızca `localhost` üzerinde doğrulanmış modeller kullanılır.
  - Uzak sağlayıcılar için sağlayıcı bazında açık izin gerekir.
- **Dil:**
  - Türkçe (varsayılan) ve İngilizce desteklenir.
  - Yapay zekâ bulguları, özetler ve PR/MR'a gönderilen yorumlar seçili dilde yazılır.
  - Proje bazında farklı bir dil seçilebilir.

### Token tasarrufu ve proje bazlı kurallar

| Özellik | Ne yapar |
|---|---|
| **Proje kuralları** | Ekip kuralları (ör. "repository dışında ham SQL yok") her incelemeye kısa bir katman olarak eklenir. |
| **Birden fazla prompt** | Ana prompta ek promptlar seçilir: *Birleşik* (tek geçiş, en ucuz) veya *Ayrı geçişler* (prompt başına bir geçiş, bulgular birleştirilir). |
| **Dinamik efor** | *Otomatik*: değişikliğin boyutu ve risk sinyallerine (auth, SQL, kripto, migration…) göre düşük/orta/yüksek seçilir. Kapsam, bağlam ve çıktı limiti buna göre ayarlanır. Claude Code `--effort`, Codex `model_reasoning_effort`; API'lerde isteğe bağlı. Düşük efor için ayrı bir hafif model tanımlanabilir. |
| **Proje hafızası** | Proje yapısı (diller, framework'ler, klasör düzeni) bir kez çıkarılıp ~1.400 karakterlik bir özet olarak saklanır ve 7 günde bir yenilenir; her incelemede yeniden taranmaz. Ekip notları eklenebilir. |
| **Artımlı inceleme** | Yeni commit'lerde yalnızca son incelemeden beri değişen dosyalar incelenir. |
| **Reddedilenleri hatırlama** | Reddettiğiniz bulgular modele bildirilir; aynısı gelirse elenir. |
| **Sıkıştırılmış prompt** | Sabit sistem promptu %40 küçüldü; diff satır başına tek numara taşır ve sabit kısım önbelleğe alınabilir (Anthropic prompt caching). Her incelemede efor, gerekçesi ve token kullanımı gösterilir. |

### Yorumlar otomatik gönderilir mi?

**Varsayılan olarak hayır.** Analiz ve yayınlama birbirinden ayrı ayarlardır:

| Politika | Davranış |
|---|---|
| **Elle** (varsayılan) | Yapay zekâ inceler ve sonuçları kaydeder; yorumlar siz onaylayıp **Yayınla**'ya bastığınızda gönderilir. |
| **Seçici otomatik** | Önem derecesi kurallarına uyan bulgular (örn. kritik/yüksek) otomatik gönderilir; diğerleri onay bekler. |
| **Tam otomatik** | Güven, önem, satır eşleme, tekrar ve eskimiş SHA kontrollerinden geçen bulgular otomatik gönderilir. |

Otomatik yayınlamayı açmak için şu adımlar gerekir:

1. Projede **Otomasyon → Bu proje için otomasyonu etkinleştir**'i açın.
2. **Yayınlama** sekmesinde *Seçici* veya *Tam otomatik* politikayı seçin.
3. Açık onay kutusunu işaretleyip ayarları kaydedin.

Hangi politika seçilirse seçilsin, DiffMind PR'ları **asla onaylamaz, değişiklik istemez veya birleştirmez**. Yorumlar yalnızca `COMMENT` olarak gönderilir.

### Kurulum

1. [Releases](https://github.com/emrebayrakk/diffmind/releases) sayfasından `DiffMind_x.y.z_x64-setup.exe` dosyasını indirip kurun.
   - Kurulum dosyası imzasız olduğu için Windows SmartScreen uyarı gösterebilir.
2. **Ayarlar → Bağlantılar** bölümünden GitHub veya GitLab ekleyin.
   - GitHub (ayrıntılı PAT): Metadata (okuma), Contents (okuma), Pull requests (okuma ve yazma).
   - GitLab: yalnızca incelemek için `read_api`, yorum yayınlamak için `api`.
3. **Yapay zekâ yönetimi** bölümünden bir sağlayıcı ekleyin.
   - CLI'lar mevcut oturumunuzu kullanır; örneğin Claude Code için bir kez `claude auth login` çalıştırın.
4. **Tüm projeler → Depoları içe aktar** ile depolarınızı ekleyin.
5. Bir PR/MR açın ve **Yapay zekâ incelemesi başlat**'a tıklayın, ya da projede otomasyonu açın.

### Kaynaktan derleme

Gereksinimler: Rust (stable), Node.js 20+ ve platformunuz için [Tauri önkoşulları](https://v2.tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev      # geliştirme
npm test               # React bileşen ve i18n testleri
npm run test:rust      # Rust birim, entegrasyon ve CLI süreç testleri
npm run tauri build    # kurulum dosyası → src-tauri/target/release/bundle/
```

Tarayıcıda demo modu (Tauri olmadan, örnek verilerle): `npm run dev` çalıştırın, ardından `http://localhost:1420/?demo` adresini açın. Ek parametreler: `&lang=en`, `&theme=light`.

### Mimari ve güvenlik

- Tüm iş mantığı Tauri'ye bağımlı olmayan `diffmind-core` Rust crate'indedir. Ayrıntılar için [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- Arayüz ağ isteği yapamaz. GitHub, GitLab ve yapay zekâ trafiğinin tamamı Rust çekirdeğinden geçer.
- CLI ajanları kabuksuz, boş bir geçici klasörde, araçlar ve MCP kapalı olarak çalışır.
- Depo içeriği güvenilmeyen veri olarak işlenir. Ayrıntılar için [docs/SECURITY.md](docs/SECURITY.md).

---

## 🇬🇧 English

DiffMind is a desktop app that runs on your computer. There is no server, no account and no telemetry. You connect your own GitHub/GitLab accounts and AI tools:

- **CLI agents:** Claude Code, Gemini CLI, Codex CLI
- **APIs:** OpenAI, Anthropic, Gemini, OpenAI-compatible APIs
- **Local models:** Ollama, LM Studio

You then decide, per repository, how reviews run and how comments are published.

### Screenshots

| Dashboard | Light theme |
|---|---|
| <img src="docs/screenshots/dashboard-en.png" alt="Dashboard" /> | <img src="docs/screenshots/dashboard-light-en.png" alt="Light theme" /> |
| **Review workspace** — findings on the exact diff lines | **Pull requests** |
| <img src="docs/screenshots/review-en.png" alt="Review" /> | <img src="docs/screenshots/pull-requests-en.png" alt="Pull requests" /> |
| **Automation center** | **AI management** |
| <img src="docs/screenshots/automation-en.png" alt="Automation" /> | <img src="docs/screenshots/ai-en.png" alt="AI management" /> |
| **Project configuration** | **Privacy** |
| <img src="docs/screenshots/project-en.png" alt="Project" /> | <img src="docs/screenshots/privacy-en.png" alt="Privacy" /> |

> The screenshots use demo data built from a real Claude Code review of a test PR ([#1](https://github.com/emrebayrakk/diffmind/pull/1)) plus a few sample projects. The findings are in Turkish because that review ran with Turkish as the review language.

### Features

- **GitHub & GitLab:**
  - GitHub.com, GitHub Enterprise Server, GitLab.com and self-managed GitLab are supported.
  - Tokens live only in the OS credential store (Windows Credential Manager, macOS Keychain, Secret Service).
- **Per-project configuration:** each repository has its own provider, model, prompt, review profile, file and branch rules, automation and publishing policy.
- **Reliable line mapping:**
  - Line numbers from the AI are validated against a Rust diff parser.
  - Inline comments are only posted to valid diff positions; anything that can't be mapped becomes a general comment.
- **Local automation:** polling, event detection (new PR/MR, new commits, ready for review…), a durable job queue, duplicate prevention and retries. Keeps running from the system tray.
- **Multi-agent review:** several models review the same PR; findings are merged and agreement between models is shown.
- **Local repository review:** uncommitted, staged, a single commit or a branch comparison; fully offline with a local model.
- **Privacy modes:**
  - *Strict Local Inference* allows only models verified to run on `localhost`.
  - Remote providers need explicit consent, given per provider.
- **Language:**
  - Turkish (default) and English.
  - AI findings, summaries and the comments posted to PRs/MRs are written in the selected language.
  - Each project can use a different language.

### Token saving & per-project rules

| Feature | What it does |
|---|---|
| **Project rules** | Team conventions (e.g. "no raw SQL outside repositories") are added to every review as a short layer. |
| **Multiple prompts** | Pick extra prompts next to the main one: *Combined* (one pass, cheapest) or *Separate passes* (one pass per prompt, findings merged). |
| **Dynamic effort** | *Auto* picks low/medium/high from change size and risk signals (auth, SQL, crypto, migrations…), and tunes scope, context and output limit to match. Claude Code `--effort`, Codex `model_reasoning_effort`; opt-in for APIs. An optional light model handles low-effort reviews. |
| **Project memory** | The project structure (languages, frameworks, layout) is summarized once into a ~1,400-character digest, refreshed every 7 days, instead of being re-scanned on every review. Team notes can be added. |
| **Incremental re-review** | After new commits, only files changed since the last review are analyzed. |
| **Remember rejections** | Findings you rejected are listed for the model and dropped if repeated. |
| **Compressed prompt** | The fixed system prompt is 40% smaller; diff rows carry one line number, and the stable part is cacheable (Anthropic prompt caching). Each review shows its effort, the reason and token usage. |

### Are comments posted automatically?

**Not by default.** Analysis and publishing are separate settings:

| Policy | Behaviour |
|---|---|
| **Manual** (default) | The AI reviews and saves results; comments are posted only when you approve them and click **Publish**. |
| **Selective auto-publish** | Findings that match per-severity rules (e.g. critical/high) are posted automatically; the rest wait for approval. |
| **Full auto-publish** | Findings that pass the confidence, severity, line-mapping, duplicate and stale-SHA checks are posted automatically. |

To turn on automatic publishing:

1. In the project, enable **Automation → Enable automation for this project**.
2. On the **Publishing** tab, choose *Selective* or *Full auto*.
3. Tick the explicit acknowledgement and save.

Whatever the policy, DiffMind **never approves, requests changes or merges**. Reviews are always posted as `COMMENT`.

### Installation

1. Download and run `DiffMind_x.y.z_x64-setup.exe` from [Releases](https://github.com/emrebayrakk/diffmind/releases).
   - The installer is unsigned, so Windows SmartScreen may warn you.
2. Add GitHub or GitLab under **Settings → Connections**.
   - GitHub (fine-grained PAT): Metadata (read), Contents (read), Pull requests (read & write).
   - GitLab: `read_api` to review only, `api` to publish comments.
3. Add a provider under **AI management**.
   - CLIs use your existing login; for Claude Code, for example, run `claude auth login` once.
4. Import repositories via **All projects → Import repositories**.
5. Open a PR/MR and click **Start AI review**, or enable automation on the project.

### Building from source

Requirements: Rust (stable), Node.js 20+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```bash
npm install
npm run tauri dev      # development
npm test               # React component and i18n tests
npm run test:rust      # Rust unit, integration and CLI process tests
npm run tauri build    # installer → src-tauri/target/release/bundle/
```

Browser demo mode (no Tauri, sample data): run `npm run dev`, then open `http://localhost:1420/?demo`. Optional parameters: `&lang=en`, `&theme=light`.

### Architecture & security

- All business logic lives in the `diffmind-core` Rust crate, which doesn't depend on Tauri. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- The UI can't make network requests. All GitHub, GitLab and AI traffic goes through the Rust core.
- CLI agents run without a shell, in an empty temporary folder, with tools and MCP disabled.
- Repository content is treated as untrusted data. See [docs/SECURITY.md](docs/SECURITY.md).

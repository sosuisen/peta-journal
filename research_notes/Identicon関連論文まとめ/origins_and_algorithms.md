# Identiconの起源とハッシュ可視化・ビジュアルハッシュ生成アルゴリズムの基礎文献

調査日: 2026-12-27(UTC)。凡例: **[査読論文]** = 査読付き会議/ジャーナル、**[学位論文/プレプリント/技報]**、**[ブログ/ソフトウェア]**。

調査上の制約(重要): このセッションでは en.wikipedia.org, arxiv.org, www.usenix.org, levien.com, www.dirk-loss.de, barro.github.io, userpages.cs.umbc.edu, www.mathematik.uni-marburg.de へ直接アクセスできず(ネットワーク許可外)、これらは**検索結果のスニペット経由でのみ確認**した。本文を直接読めたのは github.com 上のページのみ。したがって各文献の書誌(著者・年・会議名)は検索結果で確認済みだが、要約の細部(数値など)は二次的な確認にとどまるものがある。該当箇所には「未確認」と明記した。

## 1. Identiconの起源(Don Park, 2007)と、それを主題・引用対象とする学術論文はあるか

### Takeaway
Identiconは Don Park が 2007年1月18日に自身のブログで発表した「9ブロックのIP識別画像」が起源で、一次資料はブログ記事とGitHub上のソースコードであり、Identiconそのものを提案した査読論文は存在しない(見つからなかった)。学術的な先行概念は Perrig & Song (1999) のハッシュ可視化であり、Identiconを「主題」とする査読論文は今回の調査では確認できなかった(比較対象・関連研究として言及する論文はある)。

### Cited Findings
- **[ブログ] Don Park (2007-01-18) "Visual Security: 9-block IP Identification"**(自身のブログ "Daily" 上の記事。現在はInternet Archive経由)。コメント投稿者のIPアドレスから「プライバシーを保護する派生値」を作り、名前の横に9ブロックの画像として表示する機能を発表した。Wikipediaは考案日を2007年1月18日とし、Parkは元々「ビットに還元できるあらゆる情報単位を視覚的に区別する簡易な手段」として意図したと記す。アーカイブ本体は未取得(Wikipediaの参照リストがArchive.orgのコピーを指す、という検索結果による確認) — [Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon); [scrapbox(記事冒頭の転載)](https://scrapbox.io/lookdev/Identicon)
- **[ソフトウェア] Don Park, Identicon(原実装), 2007** — [github.com/donpark/identicon](https://github.com/donpark/identicon)(awesome-identiconsの一覧で確認)— [awesome-identicons](https://github.com/drhus/awesome-identicons)
- **[ブログ] Phil Haack (2007-01-22) "Identicons as Visual Fingerprints"**。Identiconを「実IPを明かさずにブログのコメント投稿者を識別する手段」と紹介した最初期の反応・.NET移植の文脈 — [haacked.com](https://haacked.com/archive/2007/01/22/Identicons_as_Visual_Fingerprints.aspx)
- 同時期の議論として、IdenticonからIPアドレスを逆算できるのではという懸念があり(Coding Horror掲示板)、Parkの実装は秘密のソルトをハッシュに混ぜていた。WikipediaのTalkページではソルトがあってもIPv4空間(約40億)は総当たり可能との異論がある — [Coding Horror discussion](https://discourse.codinghorror.com/t/identicons-for-net/639); [Talk:Identicon](https://en.wikipedia.org/wiki/Talk:Identicon)
- Wikipediaは「類似の手法は Perrig と Song の1999年のハッシュ可視化論文で既に記述されていた」と明記している — [Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon)
- 2007年中に派生実装が続出: MonsterID(Andreas Gohr, 2007)、Wavatars(Shamus Young, 2007)、WP-Identicon(Scott Sherrill-Mix, 2007)。いずれもブログ/ソフトウェアで論文ではない — [awesome-identicons](https://github.com/drhus/awesome-identicons); [splitbrain.org MonsterID記事 2007-01-20](https://www.splitbrain.org/blog/2007-01/20_monsterid_as_gravatar_fallback)
- **[ブログ] Jussi Judin (2018-02) "Avatars, identicons, and hash visualization"**。Identicon系・アバター系・OpenSSH randomart等を横断的に整理した技術ブログ。GitHubのIdenticon(5×5ピクセル)は正確なアルゴリズムが非公開であると指摘 — [barro.github.io](https://barro.github.io/2018/02/avatars-identicons-and-hash-visualization/)(本文未取得、検索スニペットによる)
- Wikipedia "Distinguishable interfaces" は「この発想は当初は純粋に学術的な研究に現れたが、WebコミュニティがIdenticonのような類似のアイデアを探求し急速に採用した」と位置づけている — [Wikipedia: Distinguishable interfaces](https://en.wikipedia.org/wiki/Distinguishable_interfaces)

### Inferences
- Identiconは「学術→実装」ではなく「ブログ発の実装が先行し、後から学術論文(鍵フィンガープリント比較研究など)が比較対象として取り込んだ」系譜である。引用する際は Park のブログ(Archive.org)とGitHubリポジトリを一次資料とし、学術的根拠は Perrig & Song 1999 を併記するのが妥当。
- Identiconを比較対象に含む学術研究は、後述の鍵フィンガープリント比較研究(Tan et al. CHI 2017 は Vash/unicorn/OpenSSH visual host key を評価)が中心で、Park式9ブロックIdenticon自体の評価実験は確認できなかった。

### Gaps
- Don Park の原ブログ記事(Archive.org)の本文・正確なURLは直接取得できなかった(web.archive.org / Wikipedia にアクセス不可)。記事タイトル "Visual Security: 9-block IP Identification" は検索クエリとscrapbox転載で整合したが、原文での逐語確認は未了。
- 「Identiconを主題とする査読論文」は英語・日本語とも見つからなかった。Google Scholar/ACM DL/IEEE Xploreを直接検索できていないため「存在しない」とは断定できない。
- GitHub Identicon(Jason Long, 2013)の公式ブログ記事 URL は未確認。

## 2. ハッシュ可視化の基礎文献(Random Art / Dhamija / Snowflake / OpenSSH randomart)

### Takeaway
基礎文献の核は Perrig & Song (CrypTEC 1999) で、Dhamija (CHI EA 2000)、Dhamija & Perrig "Déjà Vu" (USENIX Security 2000) が認証応用に展開した。それ以前の先駆は1996年の Hal Finney の「visual hash」提案と Raph Levien の PGP Snowflake(メーリングリスト/Webページで、論文ではない)。OpenSSH randomart の解析 "The drunken bishop" (2009) は著者サイト公開の文書で、査読付き出版の形跡は確認できなかった。

### Cited Findings
- **[査読論文] Adrian Perrig, Dawn Song (1999) "Hash Visualization: a New Technique to improve Real-World Security"**, Proceedings of the International Workshop on Cryptographic Techniques and E-Commerce (CrypTEC '99), pp. 131–138。DOIなし。PDF: https://users.ece.cmu.edu/~adrian/projects/validation/validation.pdf 。人間は無意味な文字列の比較が遅く不正確で、安全なパスワードも覚えにくいという2つの限界に対し、無意味な文字列を構造化画像に置き換える「ハッシュ可視化」を提案。PKIのルート鍵検証とユーザ認証に応用し、プロトタイプには Andrej Bauer の Random Art(Michael Witbrock と John Mount の genetic art の発想に基づく)を用いた — [CMU project page](https://users.ece.cmu.edu/~adrian/projects/validation/index.html); [passwordresearch.com 書誌](https://passwordresearch.com/papers/paper30.html); [Semantic Scholar](https://www.semanticscholar.org/paper/Hash-Visualization:-a-New-Technique-to-improve-Perrig-Song/57e58e630ed2b8ca2029aa970b862aa59d53a3dc)
- **[査読論文(short/extended abstract)] Rachna Dhamija (2000) "Hash visualization in user authentication"**, CHI EA '00: CHI '00 Extended Abstracts on Human Factors in Computing Systems, pp. 279–280, The Hague, 2000年4月。DOI: 10.1145/633292.633455(※依頼文に類する 10.1145/633292.633457 ではなく .633455 がACM DL上の値)。テキストパスワードの代わりに Random Art などのビジュアルハッシュを認証に使うことを提案する短報 — [ACM DL](https://dl.acm.org/doi/10.1145/633292.633455); [UC Berkeley iSchool](https://www.ischool.berkeley.edu/research/publications/2000/hash-visualization-user-authentication)
- **[査読論文] Rachna Dhamija, Adrian Perrig (2000) "Déjà Vu: A User Study Using Images for Authentication"**, 9th USENIX Security Symposium, Denver, 2000年8月, pp. 45–58。DOIなし。既に見た画像を再認する能力で認証する方式(画像は Random Art によるハッシュ可視化で生成)。ユーザ実験で Déjà Vu は参加者の90%が認証成功、パスワード/PINは約70% — [USENIX](https://www.usenix.org/conference/9th-usenix-security-symposium/deja-vu-user-study-using-images-authentication); [PDF](https://static.usenix.org/events/sec2000/full_papers/dhamija/dhamija.pdf)
- **[ブログ/Webページ・ソフトウェア] Raph Levien, "PGP Snowflake" (1996) / "Snowflakes explained"**。Levien自身の解説によれば、1996年ごろ coderpunks メーリングリストで Hal Finney が「visual hash」(名刺に印刷して鍵フィンガープリントを目視照合する等)の着想を提起し、Levienが雪片の手続き的生成として実装した(当初の動機は暗号学的に安全なビジュアルハッシュ)。Dhamija & Perrig (2000) の参考文献に Levien "PGP snowflake" (1996) が挙がる。awesome-identiconsでは掲載年が2018(キャプションは2017)となっており、これは解説ページ/再実装の年とみられる — [levien.com/snowflake-explain.html](https://levien.com/snowflake-explain.html); [Déjà Vu 参考文献](https://www.usenix.org/legacy/publications/library/proceedings/sec2000/full_papers/dhamija/dhamija_html/node22.html); [awesome-identicons](https://github.com/drhus/awesome-identicons)
- **[ソフトウェア] OpenSSH randomart(Visual Host Key)**: Alexander von Gernler によるASCIIアート実装、OpenSSH 5.1(2008年)で導入。Perrig & Song 1999 を基にしている — [rootshell.be 2008-07-15](https://blog.rootshell.be/2008/07/15/ssh-fingerprint-ascii-visualization/); [awesome-identicons](https://github.com/drhus/awesome-identicons)
- **[技報/自己公開文書(査読の形跡なし)] Dirk Loss, Tobias Limmer, Alexander von Gernler (2009-09-20) "The drunken bishop: An analysis of the OpenSSH fingerprint visualization algorithm"**。URL: http://dirk-loss.de/sshvis/drunken_bishop.pdf 。DOI・会議名は見つからず。17×9の盤面中央からビショップがフィンガープリントの2ビットごとに斜め移動し、各マスの訪問回数で文字を決めるアルゴリズムを説明し、遷移行列・到達手数・ハッシュ長と衝突数の関係など性質の初期的分析を示す — [dirk-loss.de PDF](http://dirk-loss.de/sshvis/drunken_bishop.pdf); [ResearchGate 図(衝突数)](https://www.researchgate.net/figure/Number-of-collisions-related-to-the-size-of-hashes-each-line-corresponds-to-an_fig9_265075221); [mark1626 解説](https://mark1626.github.io/posts/2021/03/16/the-drunken-bishop)
- **[査読論文] Carl M. Ellison, Steve Dohrmann (2003) "Public-key support for group collaboration"**, ACM Transactions on Information and System Security 6(4), pp. 547–565。DOI: 10.1145/950191.950195。グループ協調のセキュリティは暗号アルゴリズムだけでなくグループ生成の人間‐機械プロセスに依存すると論じ、プロトタイプNGCを提示。後続研究(Hsiao et al. 2009, Olembo et al.)で「Flag」ビジュアルハッシュの出典として引かれる — [DBLP](https://dblp.org/rec/journals/tissec/EllisonD03.html); [Scilit](https://scilit.net/publications/a8c73c174d7808e4e24fd1d48c002605)

### Inferences
- 系譜は「Finney/Levien(1996, ML・Web)→ Perrig & Song(1999, 論文化・命名)→ Dhamija(2000, 認証応用)→ OpenSSH randomart(2008, 実装)→ drunken bishop(2009, 解析)」と整理できる。Identicon(2007)はこの学術系譜と独立にWeb側から現れた。
- "The drunken bishop" は広く引用されるが正式な査読出版物ではない可能性が高く、引用時は techreport/misc 扱いが安全。

### Gaps
- Random Art 自体(Andrej Bauer)の一次資料・公開年は未確認。
- Ellison & Dohrmann 論文内で「Flag」がどう記述されているかは本文未確認(二次文献による帰属)。
- drunken bishop の本文は直接取得できず、要約は検索スニペットとResearchGateの図題に基づく。

## 3. 新しいビジュアルハッシュ/Identicon類似生成アルゴリズムを提案・評価する文献

### Takeaway
学術的に提案された方式は T-Flag / Flag Extension(2009)、SASSY(2010)、CLPS/SCoP(2013/2014)、Lobachevの鍵直接可視化(2017/2018)、MosaicVisualHash(2019)、GANベースのCEAL(2020)など。一方 Vash・Robohash・MonsterID・Wavatar・Blockies・Jazzicon・Unicornify・LifeHash などはソフトウェア/ブログのみで、論文としては比較実験(Tan et al. CHI 2017 など)の被験対象として現れる。WaveFunctionCollapseベースのIdenticon論文は見つからなかった。

### Cited Findings
学術文献(年代順):
- **[査読論文] Yue-Hsun Lin, Ahren Studer, Hsu-Chun Hsiao, Jonathan M. McCune, King-Hang Wang, Maxwell N. Krohn, Phen-Lan Lin, Adrian Perrig, Hung-Min Sun, Bo-Yin Yang (2009) "SPATE: small-group PKI-less authenticated trust establishment"**, MobiSys 2009(Wrocław), pp. 1–14。DOI: 10.1145/1555816.1555818。拡張版は IEEE Transactions on Mobile Computing 9, pp. 1666–1681 (2010)。小グループの信頼確立プロトコルで、最後に各端末がビジュアルハッシュを表示して照合する。T-Flag の出典として引かれる — [researchr](https://researchr.org/publication/LinSHMWKLPSY09); [Crossref](https://api.crossref.org/works/10.1145%2F1555816.1555818); [TMC版PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2010_IEEE_TMC.pdf)
- **[査読論文] Hsu-Chun Hsiao, Yue-Hsun Lin, Ahren Studer, Cassandra Studer, King-Hang Wang, Hiroaki Kikuchi, Adrian Perrig, Hung-Min Sun, Bo-Yin Yang (2009) "A Study of User-Friendly Hash Comparison Schemes"**, ACSAC 2009(Honolulu), pp. 105–114。400人超のオンライン実験でテキスト系・画像系のハッシュ比較方式(Base32, Random Art, Flag, T-Flag 等)を比較し、T-Flagを改良した Flag Extension(ブロック数を減らし形状を追加)を提案。T-Flagは「色覚多様性に配慮した8色×8ブロック、24ビット」。二次文献によれば Base32, Random Art, T-Flag, Flag Extension が精度・応答時間で最良(原文での数値は未確認) — [著者PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf); [ETH PDF](https://netsec.ethz.ch/publications/papers/visual_hash_acsac09.pdf)
- **[査読論文] Michael Oehler, Dhananjay Phatak, John Krautheim (2010) "Visualizing Your Key for Secure Phone Calls and Language Independence"**, VizSec 2010, pp. 64–69。暗号的に合意した通話鍵を幾何図形の配置で表示して照合する SASSY (Short Authentication SymbolS visuallY) を提案。関連研究で Random Art を論じる — [UMBC PDF](https://userpages.cs.umbc.edu/phatak/publications/VizSec2010.pdf); [DBLP VizSec 2010](https://dblp.uni-trier.de/db/conf/vizsec/vizsec2010.html)(DOI未確認)
- **[学位論文] Michael Luggen (2012) "Moji — The advent of large identifiers and how to conquer them as human"**, MSc Thesis(PDFファイル名から2012-09-14付。exascale.info = eXascale Infolab ホスト。大学名は未確認) — [PDF](https://exascale.info/assets/pdf/students/MSc_Thesis_-_Michael_Luggen__14_09_2012.pdf); [awesome-identicons](https://github.com/drhus/awesome-identicons)(内容要約は未確認)
- **[査読論文] Maina M. Olembo, Timo Kilian, Simon Stockhardt, Andreas Hülsing, Melanie Volkamer (2013) "Developing and Testing a Visual Hash Scheme"**, European Information Security Multi-Conference (EISMC 2013), Lisbon, 2013年5月8–10日, pp. 91–100。既存のビジュアルハッシュでは人は30ビット超を十分に区別できないとし、色・模様・形で60ビットを符号化する CLPS を、パイロット実験を通じて設計。https証明書検証と遠隔電子投票の検証を模した追試も実施 — [ATHENE](https://www.athene-center.de/forschung/publikationen/developing-and-testing-a-visual-hash-scheme-1818); [著者PDF](https://huelsing.net/wordpress/wp-content/uploads/2013/05/haisa-visualhash.pdf)
- **[査読論文(ジャーナル)] 同著者 (2014) "Developing and testing SCoP – a visual hash scheme"**, Information Management & Computer Security 22(4), pp. 382–392。DOI: 10.1108/IMCS-11-2013-0082。上記の拡張版(方式名が SCoP に変更)。上下に並べた2画像の比較で平均正答率97%、一方で電子投票の検証(画像想起)用途では正答率が低く適用に限界 — [Emerald](https://www.emerald.com/insight/content/doi/10.1108/IMCS-11-2013-0082/full/html); [TU/e](https://research.tue.nl/en/publications/developing-and-testing-scop-a-visual-hash-scheme/)
- **[学位論文(詳細未確認)] Josh Montegna (2015), ビジュアルハッシュの実効エントロピーに関する学位論文(指導: David Roundy)**。フラクタル(fractal flame)型ビジュアルハッシュの実効エントロピーは129.5ビット、16進表記は91.5ビットと報告し、試験した方式中フラクタルが最高と結論。正確な題名・学位種別・大学は未確認 — [nanopdf コピー](https://nanopdf.com/download/5b17e3a6a5589_pdf); 関連ソフトウェア **[ソフトウェア] David Roundy "visual-hash"**(Fractal, Flag, T-Flag, RandomArt, Identicon スタイルを実装、文書は2016-12-14付)— [readthedocs](https://visual-hash.readthedocs.io/en/latest/)
- **[査読論文] Sergej Dechand, Dominik Schürmann, Karoline Busse, Yasemin Acar, Sascha Fahl, Matthew Smith (2016) "An Empirical Study of Textual Key-Fingerprint Representations"**, 25th USENIX Security Symposium, pp. 193–208。1,047人で6種のテキスト表現を比較。16進表記は部分的プリイメージ攻撃に弱く、文ベース符号化が検出率・使用感とも最良(約97%)。画像方式ではないが、ビジュアルハッシュ研究の対照基準として必ず引かれる — [USENIX](https://www.usenix.org/conference/usenixsecurity16/technical-sessions/presentation/dechand); [Paderborn RIS](https://ris.uni-paderborn.de/record/47239)
- **[査読論文] Joshua Tan, Lujo Bauer, Joseph Bonneau, Lorrie Faith Cranor, Jeremy Thomas, Blase Ur (2017) "Can Unicorns Help Users Compare Crypto Key Fingerprints?"**, CHI '17。DOI: 10.1145/3025453.3025733。661人の被験者間実験で、現実的条件と擬似攻撃の下、テキスト表現と画像表現(Vash, unicorn, OpenSSH Visual Host Key)を比較。攻撃成功率は最良構成で6%、最悪で72%。画像表現は速く直感的だが性能のばらつきが大きい — [ACM DL](https://dl.acm.org/doi/10.1145/3025453.3025733); [著者PDF](https://joshktan.com/papers/chi17.pdf)
- **[査読論文(ジャーナル)] Oleg Lobachev (2018; オンライン2017) "Direct Visualization of Cryptographic Keys for Enhanced Security"**, The Visual Computer 34, pp. 1749–1759。DOI: 10.1007/s00371-017-1466-6(Zenodoに2017-06-24付の版)。ハッシュの可視化ではなく、短いバイナリ列(主にPGP公開鍵)自体を直接可視化し、鍵の衝突・すり替えを目視で検出できるようにする手法 — [プレプリント](https://www.mathematik.uni-marburg.de/~lobachev/papers/lobachev-viskey17-preprint.pdf); [Zenodo](https://zenodo.org/records/817656); [Bayreuth ERef](https://eref.uni-bayreuth.de/44574)
- **[査読論文(ワークショップ)] Julian Fietkau, Mandy Balthasar (2019) "Using hash visualization for real-time user-governed password validation"**, Mensch und Computer 2019 – Workshopband。DOI: 10.18420/muc2019-ws-302-04。新設計のハッシュ可視化アルゴリズム MosaicVisualHash(大小の円を重ねたステンドグラス風画像、色と形に設定可能なジッタ)と、利用者が再認すべき情報量を減らす「recognizer」機構を提案し、パスワード入力のリアルタイム自己検証に応用 — [GI Digital Library](https://dl.gi.de/handle/20.500.12116/25105); [著者ページ](https://fietkau.science/hash_visualization_password_validation); 実装 **[ソフトウェア]** [github.com/jfietkau/Mosaic-Visual-Hash](https://github.com/jfietkau/Mosaic-Visual-Hash)
- **[査読論文] Mozhgan Azimpourkivi, Umut Topkara, Bogdan Carbunar (2020) "Human Distinguishable Visual Key Fingerprints"**, 29th USENIX Security Symposium (USENIX Security '20)。任意の公開文字列からビジュアルフィンガープリントを生成するジェネレータを構築する枠組み CEAL を提案。DC-GAN類似の生成ネットワークで自然風景画像に鍵を符号化し、123ビットのエントロピーを信頼性高く符号化できるとする。人間の知覚モデルを用いた評価では Vash が unicorn より攻撃検出・比較速度で優れるとも報告。深層学習ベースのビジュアルハッシュの代表例 — [USENIX PDF](https://www.usenix.org/system/files/sec20-azimpourkivi.pdf); [Semantic Scholar](https://www.semanticscholar.org/paper/Human-Distinguishable-Visual-Key-Fingerprints-Azimpourkivi-Topkara/5c87ac7b20be65811052c2f42f543cd125fd458c)(DOI・ページ未確認)
- **[プレプリント] Livsey et al. (2021) "Performance and Usability of Visual and Verbal Verification of Word-based Key Fingerprints"**, arXiv:2106.01131。62人の実験で単語ベース鍵フィンガープリントの視覚比較と口頭比較を比べ、視覚比較は誤り検出に有効で安心感が高いが、口頭比較は容易で負荷が低いと知覚される(共著者全員・査読先は未確認)— [arXiv PDF](https://arxiv.org/pdf/2106.01131)
- **[学位論文] Jonas Ebel (2021) "Augmenting the MetaMask-Wallet with Domain Name based Authentication of Ethereum Accounts"**, Master's Thesis, TU München (sebis, 2021-04-15)。Identicon(Blockies/Jazzicon)はアドレスの「認証」を与えないという問題意識から、ドメイン名ベースの認証をMetaMaskに追加し、ユーザビリティ評価で正当性判断が有意に改善と報告。Identiconは背景として扱われる(主題ではない) — [TUM sebis](https://www.cs.cit.tum.de/sebis/student-theses-guided-research/completed-theses-guided-research/2021/masters-thesis-jonas-ebel/); [PDF](https://www.cs.cit.tum.de/fileadmin/w00cfj/sebis/thesis/210415_Ebel_Thesis.pdf)
- **[プレプリント] Enka Blanchard, Ted Selker, Alan Sherman, Levi Gabasova, Mehdi Bouhamidi, Ryan Robucci (arXiv ID 2610.39084; IDから2026年10月投稿と推定) "Usable String Matching by Humans through Overlaid Presentation: Turning Syntactic Tasks into Perceptual Tasks"**。人間による文字列比較は誤り率が最大60%に達し、文字列を重ね合わせて提示すると並置より速く、長い文字列でより正確と報告。ビジュアルハッシュ研究(Tan et al. 等)を関連研究として引く最新の流れ。著者リストはPDF前付の検索スニペットによるもので、arXivの抄録ページでは未確認 — [arXiv PDF](https://arxiv.org/pdf/2610.39084)

非学術の主要一次資料(ソフトウェア/ブログ。いずれも awesome-identicons の一覧で名称・作者・年を確認) — [awesome-identicons](https://github.com/drhus/awesome-identicons):
- **[ソフトウェア] MonsterID** — Andreas Gohr, 2007 — https://github.com/splitbrain/monsterID
- **[ブログ] Wavatars** — Shamus Young, 2007 — http://www.shamusyoung.com/twentysidedtale/?p=1462
- **[ブログ/ソフトウェア] WP-Identicon** — Scott Sherrill-Mix, 2007 — http://scott.sherrillmix.com/blog/blogger/wp_identicon/
- **[サービス] Gravatar "Retro"** — Gravatar, 2010?(年は一覧でも疑問符付き)
- **[ソフトウェア] Vash** — Terrence Cole, 2011 — https://github.com/thevash/vash
- **[ソフトウェア] RoboHash** — Colin Davis, 2011 — https://github.com/e1ven/Robohash
- **[ソフトウェア] GitHub Identicon** — Jason Long, 2013 — http://identicon.net/
- **[ソフトウェア] jdenticon** — Daniel Mester Pirttijärvi, 2014 — https://github.com/dmester/jdenticon
- **[ソフトウェア] Blockies(Ethereum)** — Alex Van de Sande, 2014 — https://github.com/ethereum/blockies
- **[ソフトウェア] Jazzicon(MetaMask)** — Dan Finlay, 2016 — https://github.com/danfinlay/jazzicon
- **[ソフトウェア] LifeHash** — Wolf McNally / Blockchain Commons, 2018 — https://github.com/BlockchainCommons/bc-lifehash
- **[ブログ] Urbit Sigils** — Urbit, 2020 — https://urbit.org/blog/creating-sigils
- **[ブログ] Hashvatars** — François Best, 2021 — https://francoisbest.com/posts/2021/hashvatars
- ほか Stitchies (2012), Bubble Identicons (2014), FlatHash (2014), IdentiHeart (2015), Florash (2015), Ringicon (2016), Hexicon (2018), HashIcon (2018), Polkadot-Identicon (2018), Solacon (2021) などが同一覧に掲載。
- ブロックチェーン分野では、Jazzicon/Blockiesをアドレスポイズニング対策の「視覚的フィンガープリント」として推奨する実務記事や、Blockiesは識別力が弱いとするデザイン論考があるが、いずれも非査読 — [DEV Community](https://dev.to/cryip/599k-lost-to-address-poisoning-a-technical-post-mortem-on-uiux-vulnerabilities-271e); [Christoph Ono "Unique Address Patterns"](https://gbks.substack.com/p/unique-address-patterns)

### Inferences
- 学術側の提案方式(T-Flag, Flag Extension, CLPS/SCoP, SASSY, MosaicVisualHash, CEAL)は「人が区別できるビット数」を実験で測る設計思想が共通し、Web側の方式(Identicon, MonsterID, Robohash, Blockies, Jazzicon)は審美性・実装容易性優先で、区別可能ビット数の検証をほぼ欠く。両者をつなぐのが Tan et al. (CHI 2017) と Azimpourkivi et al. (USENIX Security 2020) の比較評価である。
- 深層生成モデルを使うビジュアルハッシュは CEAL (2020) が確認できた唯一の査読論文で、2022–2026年に同種の後続(拡散モデル等)は今回の検索では見つからなかった。
- 「Unicorn」は Tan et al. で評価された画像方式(Unicornify系)だが、Unicornify 自体の一次資料は今回確認していない。

### Gaps
- **WaveFunctionCollapseベースのIdenticon/ビジュアルハッシュ**の論文・一次資料は見つからなかった。
- **T-Flash**という名称の方式は確認できなかった(T-Flag の誤記の可能性が高い)。
- Blockies/Jazziconを直接評価した査読ユーザ研究は見つからなかった。arXiv:2501.16681 "Blockchain Address Poisoning" はアドレスの長い16進表記の使いにくさを述べるが、Identicon評価が含まれるかは未確認 — [arXiv](https://arxiv.org/pdf/2501.16681v3)
- Montegna学位論文、Luggen学位論文の正確な書誌(大学名・学位種別)と内容は未確認。
- Unicornify、Random Art(Bauer)、Kainda et al. 等のデバイスペアリング比較研究、Google Docsの匿名動物アイコンについては確認に至らず、掲載していない。
- Google Scholar / ACM DL / IEEE Xplore / DBLP を直接横断検索できていないため、2019年以降のマイナーな提案論文(ジャーナル・国内会議)の取りこぼしがありうる。

## 4. 日本語文献(アイデンティコン/ハッシュ可視化/視覚的ハッシュ)

### Takeaway
「アイデンティコン」「ハッシュ可視化」「視覚的ハッシュ」「Identicon 論文」等で検索した範囲では、J-STAGE・IPSJ電子図書館・CiNiiに Identicon やハッシュ可視化を主題とする日本語論文は見つからなかった。ヒットしたのは技術ブログ(Qiita等)と、無関係な「知覚ハッシュ(perceptual hash)」研究のみである。

### Cited Findings
- 日本語での Identicon 情報は実装解説記事が中心: ユーザIDをMD5でハッシュ化してGitHub風Identiconを生成する解説(GitHubの実アルゴリズムは非公開のため同一かは不明との注記あり) — [Qiita: GitHubのIdenticonの生成と取得](https://qiita.com/pira/items/dd4057ef499154968f69); [Qiita: GitHub Identiconでライフゲームする](https://qiita.com/m4sks/items/4628fcb24788a0bfb940); SHA-1の先頭25文字で描画有無、残り15文字で色を決める実装解説 — [kuroeveryday blog (2017)](https://kuroeveryday.blogspot.com/2017/07/generate-identicon-like-github.html)
- 検索でヒットした学術文献は別概念の「知覚ハッシュ」: 情報処理学会研究報告 2024-IOT-064(VGG-16の層応答から知覚ハッシュを生成、菅原裕晴ほか)、電気学会論文誌C 137(10), p.1433 (2017)(DCT符号を用いる知覚ハッシュ)。いずれもIdenticon/ハッシュ可視化ではない — [IPSJ電子図書館](https://ipsj.ixsq.nii.ac.jp/ej/index.php?active_action=repository_view_main_item_detail&page_id=13&block_id=8&item_id=233080&item_no=1); [J-STAGE 電気学会論文誌](https://www.jstage.jst.go.jp/article/ieejeiss/137/10/137_1433/_pdf)
- 日本人研究者が関わる関連英語論文として、Hsiao et al. (ACSAC 2009) の共著者に Hiroaki Kikuchi(菊池浩明)が含まれる — [著者PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf)

### Inferences
- 日本語圏では Identicon は「実装Tips」として流通しており、学術的議論は英語文献(Perrig & Song 以降)に依存している可能性が高い。日本語報告書では英語文献を主軸にし、日本語は実装解説として補助的に引くのが現実的。

### Gaps
- J-STAGE / IPSJ電子図書館 / CiNii Research のサイト内検索を直接実行できていない(汎用Web検索のみ)。SCIS・CSS(コンピュータセキュリティシンポジウム)・DICOMO等の予稿に「公開鍵フィンガープリントの視覚化」「ビジュアルハッシュ」研究が存在する可能性は否定できず、各DBでの直接検索(キーワード: identicon, ビジュアルハッシュ, ハッシュ可視化, フィンガープリント 視覚化, Random Art)が必要。

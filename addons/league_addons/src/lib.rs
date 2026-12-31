//! 英雄联盟英雄包 附加包合集：全部原生代码附加包放进一个 mod（用户：「那还是做成一个附加包合集」）。
//!
//! 每个附加包仍是 `addons/league_*` 里自己的 crate（单独编译还是它自己的 DLL）；这里把它们的源码当模块编进来，
//! 用 `register` 把各自的原生效果、被动、AI 钩子和地图读取注册到同一个 `StableMod`。名字不变（`league_nocturne_dark:start`
//! 等），所以各附加包的英雄数据原样可用；游戏一个 mod 只加载一个 DLL，两个附加包的 DLL 不能放进同一个文件夹。
//! 数据（英雄副本、文字、特效）由 `assemble.py` 从各附加包的文件夹合成，路径改到 `asset/league_addons/`。
//!
//! 各附加包的日志照旧各写各的（`%APPDATA%\TeamSamoyed\TeamfightManager2\data\<附加包>.log`）。

use mod_api_stable::*;

#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_unlock_guard/src/lib.rs"]
mod unlock_guard;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_aatrox_chain/src/lib.rs"]
mod aatrox_chain;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_brand/src/lib.rs"]
mod brand;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_camille_wall/src/lib.rs"]
mod camille_wall;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_fiora_duel/src/lib.rs"]
mod fiora_duel;
#[path = "../../league_gwen/src/lib.rs"]
mod gwen;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kayle/src/lib.rs"]
mod kayle;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kayn_form/src/lib.rs"]
mod kayn_form;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_khazix/src/lib.rs"]
mod khazix;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_leesin_hop/src/lib.rs"]
mod leesin_hop;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_lillia/src/lib.rs"]
mod lillia;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nocturne_dark/src/lib.rs"]
mod nocturne_dark;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_pyke/src/lib.rs"]
mod pyke;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_rengar_bush/src/lib.rs"]
mod rengar_bush;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_renekton/src/lib.rs"]
mod renekton;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_tryndamere_rage/src/lib.rs"]
mod tryndamere_rage;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_vayne_bolts/src/lib.rs"]
mod vayne_bolts;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_vladimir_pool/src/lib.rs"]
mod vladimir_pool;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_xinzhao_guard/src/lib.rs"]
mod xinzhao_guard;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_zilean_rewind/src/lib.rs"]
mod zilean_rewind;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_zed_mark/src/lib.rs"]
mod zed_mark;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_olaf_rage/src/lib.rs"]
mod olaf_rage;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_talon_vault/src/lib.rs"]
mod talon_vault;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_senna_mist/src/lib.rs"]
mod senna_mist;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_veigar_power/src/lib.rs"]
mod veigar_power;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_syndra/src/lib.rs"]
mod syndra;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_viego_soul/src/lib.rs"]
mod viego_soul;
#[path = "../../league_zeri/src/lib.rs"]
mod zeri;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nautilus/src/lib.rs"]
mod nautilus;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_darius_ult/src/lib.rs"]
mod darius_ult;
#[path = "../../league_caitlyn/src/lib.rs"]
mod caitlyn;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_gragas/src/lib.rs"]
mod gragas;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_irelia/src/lib.rs"]
mod irelia;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kassadin/src/lib.rs"]
mod kassadin;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_corki/src/lib.rs"]
mod corki;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_braum/src/lib.rs"]
mod braum;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_mordekaiser/src/lib.rs"]
mod mordekaiser;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nidalee/src/lib.rs"]
mod nidalee;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_galio/src/lib.rs"]
mod galio;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nilah/src/lib.rs"]
mod nilah;
#[path = "../../league_bard/src/lib.rs"]
mod bard;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_sion/src/lib.rs"]
mod sion;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kindred/src/lib.rs"]
mod kindred;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_malzahar/src/lib.rs"]
mod malzahar;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_smolder/src/lib.rs"]
mod smolder;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_milio/src/lib.rs"]
mod milio;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_recall_log/src/lib.rs"]
mod recall_log;
#[path = "../../league_macro_log/src/lib.rs"]
mod macro_log;
#[path = "../../league_fight_log/src/lib.rs"]
mod fight_log;
// league_ai_watch（只读的 AI 观察）2026-11-22 起不进合集：每个玩家每 tick 都在算，过日采样里占合集的 5%；要查 AI 时
// 单独装它自己的 DLL。
// 比赛 AI 的运营钩子（league_macro / league_lane / league_kite / league_peel / league_focus）2026-11-10 用户说「就是运营钩子
// 都不要了」时删过，那次删除没进主分支，11-24 起从主分支打的合集又把它们带了回来（龙坑前耗着转圈）；2026-11-25 用户「再删掉」，
// 这次连主分支一起删。只读的记录器（macro_log / fight_log / recall_log）照旧。
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_jayce/src/lib.rs"]
mod jayce;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_elise/src/lib.rs"]
mod elise;
#[path = "../../league_katarina/src/lib.rs"]
mod katarina;
#[path = "../../league_ahri/src/lib.rs"]
mod ahri;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_garen_ult/src/lib.rs"]
mod garen_ult;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_takedowns/src/lib.rs"]
mod takedowns;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_executes/src/lib.rs"]
mod executes;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_lowhp/src/lib.rs"]
mod lowhp;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_marks/src/lib.rs"]
mod marks;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_dash_cut/src/lib.rs"]
mod dash_cut;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_counter/src/lib.rs"]
mod counter;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ult_aim/src/lib.rs"]
mod ult_aim;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ekko_rewind/src/lib.rs"]
mod ekko_rewind;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_samira_r/src/lib.rs"]
mod samira_r;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_thresh_lantern/src/lib.rs"]
mod thresh_lantern;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_yone_r/src/lib.rs"]
mod yone_r;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_jhin_whisper/src/lib.rs"]
mod jhin_whisper;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_shaco_backstab/src/lib.rs"]
mod shaco_backstab;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_sett_grit/src/lib.rs"]
mod sett_grit;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_varus_blight/src/lib.rs"]
mod varus_blight;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_xayah_feathers/src/lib.rs"]
mod xayah_feathers;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_annie_q/src/lib.rs"]
mod annie_q;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_support_pick/src/lib.rs"]
mod support_pick;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_briar_frenzy/src/lib.rs"]
mod briar_frenzy;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_teemo_shrooms/src/lib.rs"]
mod teemo_shrooms;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_yasuo_wall/src/lib.rs"]
mod yasuo_wall;
#[path = "../../league_shen_shield/src/lib.rs"]
mod shen_shield;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_tahmkench/src/lib.rs"]
mod tahmkench;
#[path = "../../league_kalista/src/lib.rs"]
mod kalista;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_drmundo/src/lib.rs"]
mod drmundo;
#[path = "../../league_pantheon/src/lib.rs"]
mod pantheon;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_orianna/src/lib.rs"]
mod orianna;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_aphelios/src/lib.rs"]
mod aphelios;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_rell/src/lib.rs"]
mod rell;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_urgot/src/lib.rs"]
mod urgot;
#[path = "../../league_reksai/src/lib.rs"]
mod reksai;
#[path = "../../league_ult_press/src/lib.rs"]
mod ult_press;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_yunara/src/lib.rs"]
mod yunara;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_swain/src/lib.rs"]
mod swain;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_renata/src/lib.rs"]
mod renata;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nasus/src/lib.rs"]
mod nasus;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_anivia/src/lib.rs"]
mod anivia;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_jarvaniv/src/lib.rs"]
mod jarvaniv;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ziggs/src/lib.rs"]
mod ziggs;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_maokai/src/lib.rs"]
mod maokai;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_gangplank/src/lib.rs"]
mod gangplank;
#[path = "../../league_wukong/src/lib.rs"]
mod wukong;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_cassiopeia/src/lib.rs"]
mod cassiopeia;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_akshan/src/lib.rs"]
mod akshan;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_poppy/src/lib.rs"]
mod poppy;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_volibear/src/lib.rs"]
mod volibear;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_rammus/src/lib.rs"]
mod rammus;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_zoe/src/lib.rs"]
mod zoe;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_yuumi/src/lib.rs"]
mod yuumi;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_quinn/src/lib.rs"]
mod quinn;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_chogath/src/lib.rs"]
mod chogath;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_karthus/src/lib.rs"]
mod karthus;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_vex/src/lib.rs"]
mod vex;
#[path = "../../league_zyra/src/lib.rs"]
mod zyra;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_graves/src/lib.rs"]
mod graves;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_warwick/src/lib.rs"]
mod warwick;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_mel/src/lib.rs"]
mod mel;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_gnar/src/lib.rs"]
mod gnar;
#[path = "../../league_shyvana/src/lib.rs"]
mod shyvana;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_sylas/src/lib.rs"]
mod sylas;
#[path = "../../league_velkoz/src/lib.rs"]
mod velkoz;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ornn/src/lib.rs"]
mod ornn;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_naafiri/src/lib.rs"]
mod naafiri;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_heimerdinger/src/lib.rs"]
mod heimerdinger;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_neeko/src/lib.rs"]
mod neeko;
#[path = "../../league_ksante/src/lib.rs"]
mod ksante;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_udyr/src/lib.rs"]
mod udyr;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_qiyana/src/lib.rs"]
mod qiyana;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ivern/src/lib.rs"]
mod ivern;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_illaoi/src/lib.rs"]
mod illaoi;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_aurora/src/lib.rs"]
mod aurora;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_azir/src/lib.rs"]
mod azir;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_zac/src/lib.rs"]
mod zac;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_singed/src/lib.rs"]
mod singed;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_belveth/src/lib.rs"]
mod belveth;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_taliyah/src/lib.rs"]
mod taliyah;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_aurelionsol/src/lib.rs"]
mod aurelionsol;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_sejuani/src/lib.rs"]
mod sejuani;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kled/src/lib.rs"]
mod kled;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_yorick/src/lib.rs"]
mod yorick;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_ambessa/src/lib.rs"]
mod ambessa;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_rumble/src/lib.rs"]
mod rumble;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_trundle/src/lib.rs"]
mod trundle;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_locke/src/lib.rs"]
mod locke;
#[path = "../../league_skarner/src/lib.rs"]
mod skarner;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_zaahen/src/lib.rs"]
mod zaahen;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_lucian/src/lib.rs"]
mod lucian;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_eggs/src/lib.rs"]
mod eggs;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_viktor/src/lib.rs"]
mod viktor;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_soraka/src/lib.rs"]
mod soraka;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_leona/src/lib.rs"]
mod leona;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_nami/src/lib.rs"]
mod nami;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_alistar/src/lib.rs"]
mod alistar;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_hecarim/src/lib.rs"]
mod hecarim;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_kogmaw/src/lib.rs"]
mod kogmaw;
#[allow(dead_code)] // items public in the add-on's own crate
#[path = "../../league_hwei/src/lib.rs"]
mod hwei;

pub const ID: &str = "league_addons";

/// A mod has one map hook: Camille's wall reader, Rengar's, Nidalee's, Maokai's and Teemo's bush readers and Qiyana's
/// terrain reader all read the map's document.
struct MapReaders;
impl StableMapCustomizer for MapReaders {
    fn customize(&self, mode: Option<GameModeKindV1>, doc: &mut StableJsonDoc<'_>) {
        camille_wall::WallReader.customize(mode, doc);
        rengar_bush::BushReader::read(mode, doc);
        nidalee::bush::BushReader::read(mode, doc);
        maokai::bush::BushReader::read(mode, doc);
        teemo_shrooms::bush::BushReader::read(mode, doc);
        qiyana::terrain::TerrainReader::read(mode, doc);
    }
}

/// A mod has one client extension slot (set_extension keeps only the last): Viego's ClockReader (the screen's match
/// clock for his possession, fed to game_places::clock for Neeko's disguise, Akshan's banner and Ornn's forge glow),
/// Akshan's revive banner, Ornn's forged items glowing on the scoreboard and the easter eggs' notices, drawn over the
/// screen (League's dragons are their own mod since league_dragons 0.3.0 and draw their notices below the eggs' ones:
/// [`league_addons_eggs_showing`]). Set after every register, so it replaces the ClockReader viego_soul::register sets.
struct BundleClient;
impl StableExtension for BundleClient {
    fn post_update(&self, ctx: &mut StableClient<'_>, dt: u64) {
        // 存档对齐的闸门：离开标题画面（读档、新生涯……）以后就不再换存档文件
        save_sync::note_scene(ctx.scene_kind().map(|k| k.code()));
        viego_soul::view::ClockReader.post_update(ctx, dt);
        // 显示钩子：第一帧挂上，之后被跳过就接回来（要上面喂过的屏幕时钟）
        game_places::hook::tick();
    }

    fn post_render(&self, ctx: &mut StableClient<'_>) {
        akshan::banner::draw(ctx);
        ornn::fx::draw(ctx);
        eggs::notice::draw(ctx);
    }
}

/// For league_dragons.dll (its own mod since its 0.3.0, the user 2026-11-10: 「把我们的龙魂也单独做成mod开关啊」): the
/// easter eggs' notice lanes in use on screen at sim tick `t` of the match and set (m, s) - bit 0 a banner, bit 1 a toast
/// - so that its notices go below them (as when the bundle drew both). It looks this up in league_addons.dll by name
/// each frame until found (GetProcAddress); 0 when the notes are busy.
#[no_mangle]
pub extern "C" fn league_addons_eggs_showing(m: u64, s: u64, t: usize) -> u32 {
    let Ok(notes) = eggs::notice::NOTES.try_lock() else { return 0 };
    let banner = eggs::notice::showing(&notes, Some((m, s)), true, t).is_some();
    let toast = eggs::notice::showing(&notes, Some((m, s)), false, t).is_some();
    banner as u32 | (toast as u32) << 1
}

/// A mod has one match hook too (set_match_hook keeps only the last): Karthus's `Respawns` (a fallen spirit's respawn
/// cut), the League easter eggs (league_eggs), Lucian's `Aim` (the flag of the side his R fires to, read by his
/// display hook), K'Sante's `Cap` (All Out's health held at 65%), Kog'Maw's `Forms` (his void forms run and burst while he
/// is dead: a dead champion's passive does not run), League's rule that hard crowd control interrupts dashes (league_dash_cut: a stun, taunt, fear or charm stops a dash the game keeps going) and the read-only macro and fight logs (league_macro_log, league_fight_log, last: they only
/// read) all watch every tick of every simulation, called here one after the other, Karthus's first as it always ran. Set after every register, so it replaces the ones karthus::register and kogmaw::register set.
struct BundleMatch;
impl StableMatchHook for BundleMatch {
    fn on_match_start(&self, sim: &mut StableSim<'_>) {
        karthus::Respawns.on_match_start(sim);
        eggs::Eggs.on_match_start(sim);
        lucian::Aim.on_match_start(sim);
    }

    fn on_match_tick(&self, sim: &mut StableSim<'_>, rng_seed: u64) {
        karthus::Respawns.on_match_tick(sim, rng_seed);
        eggs::Eggs.on_match_tick(sim, rng_seed);
        lucian::Aim.on_match_tick(sim, rng_seed);
        ksante::Cap.on_match_tick(sim, rng_seed);
        kogmaw::Forms.on_match_tick(sim, rng_seed);
        hwei::Relay.on_match_tick(sim, rng_seed);
        dash_cut::Cut.on_match_tick(sim, rng_seed);
        macro_log::Watch.on_match_tick(sim, rng_seed);
        fight_log::Watch.on_match_tick(sim, rng_seed);
    }

    fn check_match_end(&self, sim: &mut StableSim<'_>) -> Option<bool> {
        karthus::Respawns.check_match_end(sim).or_else(|| eggs::Eggs.check_match_end(sim))
    }
}

fn init(host: &StableHost) -> StableMod {
    // 生涯存档跟着大地图 mod 的开关自动对齐（用户 2026-12-12：「做自动刷新」）：后台线程，只在玩家读档前换文件，
    // 见 addons/save_sync
    save_sync::start();
    let mut module = StableMod::new(ID);
    // 整身变身的显示钩子晚挂（2026-11-21）：各英雄登记时只记下，所有 mod 加载完、第一帧（BundleClient）再换槽
    game_places::hook::defer();
    // its hook runs after every other one whatever the order here (the top priority): a skill2 / ult still
    // level-locked in the final input becomes an attack or a stand (league_unlock_guard/README.md)
    unlock_guard::register(host, &mut module);
    counter::register(host, &mut module);
    nocturne_dark::register(host, &mut module);
    camille_wall::register(host, &mut module);
    zilean_rewind::register(host, &mut module);
    leesin_hop::register(host, &mut module);
    aatrox_chain::register(host, &mut module);
    kayn_form::register(host, &mut module);
    tryndamere_rage::register(host, &mut module);
    xinzhao_guard::register(host, &mut module);
    pyke::register(host, &mut module);
    khazix::register(host, &mut module);
    gwen::register(host, &mut module);
    fiora_duel::register(host, &mut module);
    vayne_bolts::register(host, &mut module);
    brand::register(host, &mut module);
    renekton::register(host, &mut module);
    lillia::register(host, &mut module);
    kayle::register(host, &mut module);
    vladimir_pool::register(host, &mut module);
    rengar_bush::register(host, &mut module);
    zed_mark::register(host, &mut module);
    olaf_rage::register(host, &mut module);
    talon_vault::register(host, &mut module);
    senna_mist::register(host, &mut module);
    veigar_power::register(host, &mut module);
    syndra::register(host, &mut module);
    // Viego sets his ClockReader as the client extension; BundleClient (set at the end) replaces it and calls it, with
    // Akshan's banner: an add-on that needs the client extension goes into BundleClient (game_places/src/clock.rs)
    viego_soul::register(host, &mut module);
    zeri::register(host, &mut module);
    nautilus::register(host, &mut module);
    darius_ult::register(host, &mut module);
    caitlyn::register(host, &mut module);
    gragas::register(host, &mut module);
    irelia::register(host, &mut module);
    kassadin::register(host, &mut module);
    corki::register(host, &mut module);
    braum::register(host, &mut module);
    mordekaiser::register(host, &mut module);
    nidalee::register(host, &mut module);
    galio::register(host, &mut module);
    nilah::register(host, &mut module);
    bard::register(host, &mut module);
    sion::register(host, &mut module);
    kindred::register(host, &mut module);
    malzahar::register(host, &mut module);
    smolder::register(host, &mut module);
    milio::register(host, &mut module);
    recall_log::register(host, &mut module);
    macro_log::register(host, &mut module);
    fight_log::register(host, &mut module);
    jayce::register(host, &mut module);
    elise::register(host, &mut module);
    katarina::register(host, &mut module);
    ahri::register(host, &mut module);
    garen_ult::register(host, &mut module);
    takedowns::register(host, &mut module);
    executes::register(host, &mut module);
    lowhp::register(host, &mut module);
    marks::register(host, &mut module);
    ult_aim::register(host, &mut module);
    ekko_rewind::register(host, &mut module);
    samira_r::register(host, &mut module);
    thresh_lantern::register(host, &mut module);
    yone_r::register(host, &mut module);
    jhin_whisper::register(host, &mut module);
    shaco_backstab::register(host, &mut module);
    sett_grit::register(host, &mut module);
    varus_blight::register(host, &mut module);
    xayah_feathers::register(host, &mut module);
    annie_q::register(host, &mut module);
    support_pick::register(host, &mut module);
    briar_frenzy::register(host, &mut module);
    teemo_shrooms::register(host, &mut module);
    yasuo_wall::register(host, &mut module);
    shen_shield::register(host, &mut module);
    tahmkench::register(host, &mut module);
    kalista::register(host, &mut module);
    drmundo::register(host, &mut module);
    pantheon::register(host, &mut module);
    orianna::register(host, &mut module);
    aphelios::register(host, &mut module);
    rell::register(host, &mut module);
    urgot::register(host, &mut module);
    reksai::register(host, &mut module);
    ult_press::register(host, &mut module);
    yunara::register(host, &mut module);
    swain::register(host, &mut module);
    renata::register(host, &mut module);
    nasus::register(host, &mut module);
    anivia::register(host, &mut module);
    jarvaniv::register(host, &mut module);
    ziggs::register(host, &mut module);
    maokai::register(host, &mut module);
    gangplank::register(host, &mut module);
    wukong::register(host, &mut module);
    cassiopeia::register(host, &mut module);
    akshan::register(host, &mut module);
    poppy::register(host, &mut module);
    volibear::register(host, &mut module);
    rammus::register(host, &mut module);
    zoe::register(host, &mut module);
    yuumi::register(host, &mut module);
    quinn::register(host, &mut module);
    chogath::register(host, &mut module);
    karthus::register(host, &mut module);
    vex::register(host, &mut module);
    zyra::register(host, &mut module);
    graves::register(host, &mut module);
    warwick::register(host, &mut module);
    mel::register(host, &mut module);
    gnar::register(host, &mut module);
    shyvana::register(host, &mut module);
    sylas::register(host, &mut module);
    velkoz::register(host, &mut module);
    ornn::register(host, &mut module);
    naafiri::register(host, &mut module);
    heimerdinger::register(host, &mut module);
    neeko::register(host, &mut module);
    ksante::register(host, &mut module);
    udyr::register(host, &mut module);
    qiyana::register(host, &mut module);
    ivern::register(host, &mut module);
    illaoi::register(host, &mut module);
    aurora::register(host, &mut module);
    azir::register(host, &mut module);
    zac::register(host, &mut module);
    singed::register(host, &mut module);
    belveth::register(host, &mut module);
    taliyah::register(host, &mut module);
    aurelionsol::register(host, &mut module);
    sejuani::register(host, &mut module);
    kled::register(host, &mut module);
    yorick::register(host, &mut module);
    ambessa::register(host, &mut module);
    rumble::register(host, &mut module);
    trundle::register(host, &mut module);
    locke::register(host, &mut module);
    skarner::register(host, &mut module);
    zaahen::register(host, &mut module);
    lucian::register(host, &mut module);
    eggs::register(host, &mut module);
    viktor::register(host, &mut module);
    soraka::register(host, &mut module);
    leona::register(host, &mut module);
    nami::register(host, &mut module);
    alistar::register(host, &mut module);
    hecarim::register(host, &mut module);
    kogmaw::register(host, &mut module);
    hwei::register(host, &mut module);
    dash_cut::register(host, &mut module);
    module.set_map_customizer(MapReaders);
    module.set_extension(BundleClient);
    module.set_match_hook(BundleMatch);
    host.log(
        LogLevel::Info,
        "league_addons loaded: Nocturne darkness, Camille wall hook, Zilean true rewind, Lee Sin W dash, Aatrox chain, Kayn forms, Tryndamere low-health rage, Xin Zhao far-damage guard and Three Talon Strike cutting his other cooldowns, Pyke exact execute, Kha'Zix vision and evolutions, Gwen % max-health magic cuts, Fiora's Grand Challenge Vitals, Vayne's Silver Bolts per target and Condemn stunning only on walls (aimed at those with a wall behind them), Brand Blaze stacks on each enemy, Renekton's Fury below half health, Lillia's Dream Dust magic and a sleep that breaks on damage, Kayle's ascension kept through death, Vladimir's Sanguine Pool at low health, Rengar's leap from the map's bushes, Zed's Contempt and Death Mark from health and damage, Olaf's Berserker Rage from missing health, Talon's Assassin's Path over walls, Senna's Mist and Veigar's ability power kept through death, Syndra's W lifting minions and monsters, Viego's possession, Zeri's wall laser, shield steal and charge by moving, Nautilus's Dredge Line hooking walls, Darius's Noxian Guillotine only for a kill, Caitlyn's early lane pressure (Q and shots at the enemy laner), Gragas's Explosive Cask aimed behind the enemies, Irelia's Bladesurge resets and wave hops, Kassadin's exact Void Stone, Force Pulse charged by casts nearby and Riftwalk's landing, Corki's missiles aimed and Valkyrie escapes, Braum's Concussive Blows per champion (allies' attacks too), Unbreakable from the shield's side and Glacial Fissure's line, Mordekaiser's Realm of Death duel and Indestructible from the damage, Nidalee's whole-body cougar, Prowl in brush and her javelin's and hunt pounce's targets, Galio's Shield of Durand after 12 s untouched, its taunt by the champions near and Hero's Entrance beside the ally in the worst fight, Nilah's Joy Unending heals and shields, Jubilant Veil when struck and Apotheosis's timing, Bard's smart Magical Journey clear of walls, Sion's Glory in Death zombie and Soul Furnace from every kill, Kindred's Lamb's Respite only to save someone about to die, Malzahar's Void Shift as in League and Malefic Visions jumping on every death, Smolder's stacks kept through death, his tier-3 execute and Flap over walls, Milio's Fired Up! burning on an ally's next hit and Breath of Life only to save, with a real cleanse, a read-only recall log, a read-only marksman AI log, Jayce's whole-body cannon, Thundering Blow toward his side and the smart gate shot, Elise's whole-body spider and her Cocoon's, Rappel's and hunt's targets, Katarina's smart Shunpo onto her daggers with Voracity on every takedown, Shen's ult shield from his maximum health, Tahm Kench's An Acquired Taste per champion, real grey health, Devour saving the ally in danger and Abyssal Dive only with allies beside him, Kalista's hop forward, back or sideways, her Oathsworn hurled by Fate's Call and Rend's execute, with Rend's lock and Fate's Call shorter by level, Dr. Mundo's real block of the first hard crowd control, Infected Bonesaw by current health, Blunt Force Trauma by missing health, Heart Zapper's real grey health and Maximum Dosage when his health runs low, Pantheon's Aegis Assault blocking the front only, Comet Spear's execute and Grand Starfall's spot, Orianna's Ball flying from where it is, Command: Protect to the ally in danger and Command: Shockwave for a kill, Aphelios's whole-body weapon forms, League's weapon queue and Severum when low, Rell's whole body on foot, Break the Mold per champion, shield-breaking Shattering Strike and Full Tilt toward, and Rek'Sai's burrowed body, tunnels and Void Rush by real health, Urgot's Echoing Flames by direction and Fear Beyond Death's real execute, Swain's Soul Fragments kept through death and his whole-body demon, Nasus's Siphoning Strike stacks kept through death, Fury of the Sands halving Q only and his whole big body, and Yunara's Untouchable Shadow toward or away, Kanmei's Steps faster toward a champion, Transcend One's Self by real health and her Transcendent body, Renata's Leverage popped by her allies' hits, League's Bailout and a real berserk, and Anivia's Rebirth egg (on lethal damage, its cooldown kept through death), a real Crystallize wall and Frostbite doubled on Iced targets, Jarvan IV's real Cataclysm rock ring, Ziggs's Satchel Charge thrown as in League (pushing from the blast, hexploding low towers) with Bouncing Bomb bouncing on along the throw and Short Fuse x1.75 on towers, Maokai's Sap Magic healing % max health (readied by enemy skills too) with saplings bursting bigger in brush, and Gangplank's Remove Scurvy cleansing (also eaten at low health) with Powder Kegs chaining, Wukong's Stone Skin regenerating % max health, Cassiopeia's Twin Fang on the poisoned target with Petrifying Gaze by facing, Akshan's Dirty Fighting per target, Comeuppance from missing health and his Scoundrels' victims revived (with a banner on screen), and Poppy's Steadfast Presence stopping dashes, Heroic Charge stunning on walls and Keeper's Verdict sending champions toward their fountain, and Volibear's chain lightning to the 4 nearest, Frenzied Maul's mark kept on the champion bitten and Stormbringer leaping into the crowd and silencing towers, Rammus's rolling Powerball and spiked shell, and Zoe's sleep broken by damage, Paddle Star by the distance flown and Spell Thief's shards, Yuumi riding her ally with no time limit, untargetable, casting from his head, shielding him with Zoomies and hopping to the ally who needs her, Quinn's ride on Valor with Skystrike when it runs out Cho'Gath's Feast stacks kept through death with Feast only for a kill, Karthus's Death Defied spirit, Vex's Gloom on each enemy (dashes too) with Shadow Surge's reset and Zyra's seeds on the ground growing plants that strike champions first, and Graves's Quickdraw cooldown per pellet, pellet knockback, Collateral Damage's cone and his combos (Quickdraw after the first shell, Collateral Damage for a kill), and Warwick's Eternal Hunger and Blood Hunt by health with his combos (Primal Howl before Jaws of the Beast, Jaws after Infinite Duress, Infinite Duress at a champion under a quarter), and Sylas's Hijack by the robbed champion's class with Kingslayer by missing health and his combos (Chain Lash after Abduct, the stolen ultimate kept for two champions or a wounded one), and Mel's Overwhelm execute and Rebuttal sending enemy projectiles back with her combos (Solar Snare before Radiant Volley, Golden Eclipse only for a kill or two champions stacked), and Ornn's real magma pillar, quakes on pillars and walls, Brittle per champion, Living Forge raising every item's stats (the forged items glowing gold with a little anvil on the scoreboard) and his combos (the pillar before the charge, a champion beside the pillar charged, Brittle champions hit first), and Naafiri's second dagger executing by missing health, Hounds' Pursuit again on every takedown, a smart ult and four hounds in the roar, and Heimerdinger's turrets firing visible shots from their muzzles with Hextech Affinity by his side's towers too, Neeko's disguise as an ally, K'Sante's All Out body, and Udyr's Iron Mantle by health with his whole-body stances, Qiyana's Terrashape from the terrain, Edge of Ixtal's line and thrown blade, Royal Privilege per enemy and Supreme Display of Talent by the terrain, and Ivern's Friend of the Forest groves with Brushmaker's brush as a real brush (Rengar pounces from it, Qiyana takes grass from it), and Illaoi's tentacles on the walls' edges striking the lessoned and Vessels first, with Test of Spirit's echo and leash, and Aurora's Across the Veil at low health and Between Worlds' rift with League's border, and Azir's Sun Disc on a fallen tower every 90 s, his soldiers' sand line and League's 660 reach, with his guards facing the charge, and Zac's Cell Division (lethal damage melts him into a puddle that reforms him unless destroyed, once every 5 minutes, its cooldown kept through death), and Singed's Fling knocking up over his shoulder, rooting only in his glue, and Bel'Veth's Royal Maelstrom at low health with her lavender stacks kept through death, and Taliyah's Weaver's Wall as real terrain (the upright wall and the one she rides) with Rock Surfing near terrain, and Aurelion Sol's stardust kept through death with Singularity's centre executing by real health and Astral Flight as his own ability (breathing as he flies), and Sejuani's Frost on each enemy champion, her shatter on anyone's stun, slow immunity in her Frost Armour and Arctic Assault stopping at the first champion, and Kled's Skaarl with his own health, Bear Trap on a Rope's rope snapping and his whole body on foot, Shyvana's whole-body dragon, and Rumble's whole-body red-hot Overheat, and Trundle's King's Tribute from every death near him, a Frozen Domain fixed on the ground, Pillar of Ice as terrain and League's Chomp and Subjugate steals, and Skarner's Quaking on each enemy champion, Ixtal's Impact stunning only on walls and Impale dragging the first three champions, and Lucian walking with both pistols levelled while The Culling fires, and the League easter eggs between our heroes (Rengar and Kha'Zix's hunt and the War for the Freljord announced on screen with an ice crown for its queen, cops and robbers counting takedowns for a gold each, Thresh and Senna's souls, Zilean and Volibear's grudge, Zyra's plants and zombies, lonely ninjas, the cougar's charm, Leona's Sunlight sparing sunglasses and Fizz's shark swallowing yordles), Zyra's plants growing in Leona's sunlight and Cassiopeia buying no boots, and Viktor's Glorious Evolution by Hex Fragments with Gravity Field's Heavy Gravity on each enemy, and Soraka's Wish healing more on allies under 40% health, and Leona's Sunlight detonated by her allies' hits, and Nami's Tidecaller's Blessing on the blessed one's next three hits, and Alistar's Triumph from his crowd control and the deaths near him, and Hecarim's Rampage cooldown shorter for each stack, and Kog'Maw's Icathian Surprise as a void form of his own body that runs at the nearest enemy champion and bursts, and League's rule that a stun, taunt, fear or charm interrupts a dash, and Layer 3 reactive counter-combos (shared ThreatRadar, Syndra fast E-Q peel and hold discipline, Poppy reactive Steadfast Presence and wall-slam/peel follow-ups).",
    );
    module
}

declare_stable_mod!(init, requires = 9);

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every add-on's log header prints its own version (its mod.mod_info's: build.rs hands each its
    /// ADDON_VERSION_<id>), not this crate's CARGO_PKG_VERSION or a written-out one that goes stale (2026-11-02: 61
    /// headers read v0.1.0, Sylas's said 0.2.1 at 0.2.43).
    #[test]
    fn every_add_on_prints_its_own_version() {
        let addons = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut n = 0;
        for entry in std::fs::read_dir(addons).unwrap().flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            let (lib, info) = (entry.path().join("src").join("lib.rs"), entry.path().join("mod.mod_info"));
            if !id.starts_with("league_") || id == "league_addons" || !lib.is_file() || !info.is_file() {
                continue;
            }
            // CI checks out with core.autocrlf: CRLF line ends there
            let src = std::fs::read_to_string(&lib).unwrap().replace("\r\n", "\n");
            assert!(src.contains(&format!("option_env!(\"ADDON_VERSION_{id}\")")), "{id}: its VERSION is not its mod.mod_info's");
            assert!(src.contains("v{VERSION}") || src.contains("\n        VERSION,\n"), "{id}: the header does not print VERSION");
            n += 1;
        }
        assert!(n > 100, "only {n} add-ons found");
        let ornn = std::fs::read_to_string(addons.join("league_ornn").join("mod.mod_info")).unwrap();
        let v = option_env!("ADDON_VERSION_league_ornn").expect("build.rs gave no versions");
        assert!(ornn.contains(&format!("\"version\": \"{v}\"")), "league_ornn {v} is not its mod.mod_info's");
    }
}

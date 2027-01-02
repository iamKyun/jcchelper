'use strict';
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const engine=require('../ui/engine');
const playbook=require('../ui/playbook');
const season=require('../ui/season');
const root=path.resolve(__dirname,'..');
const read=f=>JSON.parse(fs.readFileSync(path.join(root,f),'utf8'));
const smokeDir=process.argv[2]?path.resolve(process.argv[2]):path.join(root,'.work/smoke');
const output=name=>path.join(smokeDir,name);
const report=name=>JSON.parse(fs.readFileSync(output(name),'utf8'));
const live=read('.work/sync-test/library.json');
if(process.argv[2]){
  const staged=report('data/library.json');
  assert.equal(staged.version,live.version);
  assert.equal(staged.set,live.set);
  const codes=db=>db.comps.map(c=>[c.compId,c.gameCode]);
  assert.deepEqual(codes(staged),codes(live),'test copy and current roster codes differ');
}
const smoke=report('smoke.json');
assert.equal(smoke.error,undefined,smoke.error);
assert.deepEqual(smoke.brand,['金铲铲搭子 - Golden Spatula Buddy','金铲铲搭子']);
assert.equal(smoke.appVersion,'v'+read('src-tauri/tauri.conf.json').version+'-beta');
assert.equal(smoke.previewUpgrade,true,'Preview builds must display their matching stable release');
assert.equal(smoke.iconArt,true,'Use the local artwork and independent navigation gestures');
assert.equal(smoke.soundSettings,true,'Restore and preview independent sound preferences');
assert.equal(smoke.voiceCatalog,true,'Only installed voice clips can be previewed or enabled');
const voiceDir=path.join(root,'src-tauri/sounds/voice');
const recorded=fs.existsSync(voiceDir)?fs.readdirSync(voiceDir).filter(file=>file.endsWith('.wav')):[];
assert.equal(smoke.voiceCount,recorded.length,'WebView preview count must match this build’s packaged lines');
assert.equal(smoke.corgiTransitions,true,'Pause and resume the knight, salute once and honor reduced motion');
assert.equal(smoke.versionFits,true);
assert.equal(smoke.scoutOrder,true,'older scouting frame must not replace newer evidence');
assert.deepEqual(smoke.settingsLabels,['通用','AI 教练','数据','使用说明','关于']);
for(const key of ['coachSettings','guideFilters','guideCopy','reopenStrategy','seasonSections','seasonReadOnly','profileToggle','syncRecovery','backgroundArt'])assert.equal(smoke[key],true,key);
for(const key of ['dataSettings','about','aboutSmall'])assert.ok(smoke[key].width>=800,key);
for(const key of ['corgi','mascotMotion','mainPool','mainPriority','notebook','studio','studioBoards','formSwap','allBoardCells','autoSea','learnedTeam'])assert.equal(smoke[key],true,key);
for(const key of ['coachScale','coachDraw','coachHand','coachHold','coachReturn','coachPath'])assert.equal(smoke[key],true,key);
for(const key of ['traitCompare','traitTrack','traitExplain','traitByName','traitWatch','traitBudget','traitStale','traitFits','traitHeld','traitConflict','traitOff','traitNearby','trackOther'])
  assert.equal(smoke[key],true,key);
for(const key of ['traitOptions','traitLookup','traitNearbyCard','traitNarrow','traitBench'])assert.ok(smoke[key].width>=800,key);
assert.equal(smoke.matchLogging,true,'diagnostics switch');
assert.equal(smoke.logPrivacy,true,'diagnostics excludes player metadata');
const logSample=report('diagnostic-sample.json');
assert.deepEqual(logSample.moves.map(m=>m.estimate),[7,8,9]);
assert.equal(logSample.quest.count,5);
assert.equal(logSample.moves[0].in,'4561');
assert.equal(logSample.moves[0].out,'2556');
assert.equal(JSON.stringify(logSample).includes('private_'),false);
assert.deepEqual(smoke.sourceLinks,['https://jcc.datatft.com/comps']);
assert.equal(smoke.openingGuide,true,'攻略图只标明前期与成型共用的弈子');
for(const key of ['creditsTip','creditPlacement','creditsFit','creditsGrouped'])assert.equal(smoke[key],true,key);
for(const field of ['fromList','guideOpen','stageHero','hexHero','keepGuide','equipHero','lockGuide','listTop','libraryGuide','noCodeGuide','manualGuide','sideHero','sideRemove','liveGuide','coachHero','stayList','coachGuide','guideFits','heroFits']){
  assert.equal(smoke[field],true,field);
}
const kayle=live.comps.find(c=>c.name==='五杀摇滚');
assert.equal(smoke.decisionReplay,true,'one critical decision per match, separate display and board evidence');
assert.deepEqual(smoke.pairBudget,{lowPath:[['roll','4569',3,6],['roll','4569',2,6],['roll','4569',1,6]],
  carry:'4558',verified:true,seen:true,cost:true,stop:6,buy:'4569',revoked:true});
assert.equal(smoke.coachOutlook,true,'the hypothesis, reserve and fallback must use the active board only');
assert.equal(smoke.m1LateReply,true,'a late mark cannot follow a card into a different shop slot');
assert.deepEqual(smoke.planReview,{menu:'roll',first:'roll',reduced:['roll','4569',1,56],
  revised:true,silent:true,stopped:true,action:'roll',calls:2,compared:true,steps:[true,true]},
  'full Rig comparison must keep the shorter budget across stores');
{
  const m=smoke.m1Rounds;
  assert.deepEqual(m.burst,[['roll','4569',2,54],['roll','4569',1,54]]);
  for(const key of ['withdrawn','once','cleared','noBuy','stop','preview','revoke','confirmed','quiet'])
    assert.equal(m[key],true,'M1 WebView replay · '+key);
  const target={id:'5557',slot:4,star:1,row:3,col:5};
  assert.deepEqual(m.next,{...target,level:9},'level preview must wait for the next real level');
  assert.deepEqual(m.deploy,target,'confirmed level allows the one verified bench position');
}
assert.deepEqual(smoke.kayleItems,kayle.equips.filter(e=>e.heroId==='4558').map(e=>e.equipId));
assert.equal(smoke.recipes,6);
assert.equal(smoke.popular,5);
assert.equal(smoke.kayleStats[0],live.heroStats['4558'].top4Rate.toFixed(2)+'%');
for(const name of ['versionGear','pickHero','pickFees','mainUpdate','jumpBuild','wideGuideFits'])assert.equal(smoke[name],true,name);
assert.ok(live.heroes.every(h=>live.heroStats[h.id]?.recommendedEquips.some(e=>live.items.some(i=>i.id===e.equipId))));
assert.equal(smoke.singleGlass,true);
assert.equal(smoke.appearance,true);
for(const key of ['gameFirst','deskControls','deskUnlock','shelfIsolated','detailInLibrary','favoriteUI'])assert.equal(smoke[key],true,key);
for(const field of ['unified','prefRestored','draft','discarded','syncPending','iconResume','visionReady','visionClassifiers','visionCoverage','restoreLibrary','tooltip','smallTooltip','staySettings','saveUI','focusTip','confirmReset','liveIcon']){
  assert.equal(smoke[field],true,field);
}
for(const field of ['appUpdateLocal','appUpdateCheck','appUpdateLatest','appUpdateMissing','appUpdateAvailable','appSource','appSourceFits',
  'appUpdateEscaped','appUpdateDownload','appCancelDownload','appUpdateIndex','appUpdatePortable','appUpdateKeepsData','appUpdateInstall','appUpdateBlocked','appUpdateRetry','restartUpdate',
  'appUpdateIdle','appUpdateFits','appUpdateScroll','updatePrefRestored','autoCheck','updateLimit','markdown','notifyUpdate','skipUpdate']){
  assert.equal(smoke[field],true,field);
}
assert.ok(smoke.buttonChecks>=12);
for(const field of ['mainCaptions','settingCaptions','narrowCaptions','rosterCaptions','strategyIcon'])assert.equal(smoke[field],true,field);
for(const field of ['profileDraft','profileAdd','profileSwitch','profileProbe','profileLate','profileDelete'])assert.equal(smoke[field],true,field);
assert.ok(smoke.profiles.width>=800);
for(const field of ['llmFields','modelsDraft','modelFilter','modelKeyboard','modelPick','modelClear','modelsSaved','modelsLate','reviewInterrupt'])assert.equal(smoke[field],true,field);
assert.ok(smoke.modelPicker.width>=800);
assert.deepEqual(smoke.toolPages,['overview','board','gear','hex','rivals']);
assert.deepEqual(smoke.settingsFit,[true,true,true,true,true]);
assert.match(smoke.glassPrimary,/gradient/);
assert.equal(smoke.glassExpanded,true);
assert.deepEqual(smoke.rig.steps,[true,true,true]);
assert.equal(smoke.rig.calls,3);
assert.equal(smoke.nativeMarker,true,'loopback mark agrees with native overlay pixel and HUD log');
assert.equal(smoke.boardMark,true,'validated Rig position reaches HUD and timeline');
assert.equal(smoke.markerReceipts,true,'only a matching field receipt updates the current suggestion, once');
assert.ok(smoke.rig.replies[0].tools.includes('mark_board'));
for(const name of ['compare_tempo','compare_traits','unlock_routes','check_swap'])assert.ok(smoke.rig.replies[0].tools.includes(name),name);
assert.equal(smoke.rig.replies[0].review.marker,'model');
assert.equal(smoke.rig.replies[1].review.marker,'linked');
assert.deepEqual(smoke.rig.replies[1].mark,{kind:'shop',id:'4558'});
assert.ok(smoke.rig.replies[1].tools.includes('mark_shop')&&smoke.linkedBuy);
assert.deepEqual(smoke.linkSteps,Array(7).fill(true));
assert.deepEqual(smoke.linkedActions,[['buy','model',2],['deploy','model',2],['hold','',1],['deploy','model',2]]);
assert.deepEqual(smoke.linkedMarks,[{kind:'shop',id:'4568'},{kind:'deploy',id:'4568',off:'1563'},null,{kind:'deploy',id:'1563',off:'4568'}]);
assert.equal(smoke.linkedCues,true);
assert.ok(fs.statSync(output('hud-linked.png')).size>16000);
for(const key of ['reasoningRecord','stableTraits','effortGeneric','effortDeclared','effortSwitch','effortSaved','effortClear','earlySaving','savingRefresh','savingShop','manualHex','forecast','recheck','iconGuard','manualStreak'])assert.equal(smoke[key],true,key);
assert.ok(fs.statSync(output('hud-tempo.png')).size>10000);
assert.deepEqual(smoke.rig.replies.map(m=>m.calls),[2,1]);
for(const r of smoke.rig.replies){
  assert.equal(r.managed,false);
  for(const t of ['read_state','rank_comps','economy_plan','plan_rounds','lookup_guide','validate_action'])assert.ok(r.tools.includes(t));
}
assert.equal(smoke.unlimited,true);
assert.equal(smoke.rig.meter,'3 次');
assert.match(smoke.rig.detail,/主力优先，掉一档利息也拿。买后停刷。/);
assert.deepEqual(smoke.rig.progressSteps,['compared','tempo','purchase','compared']);
assert.deepEqual(smoke.rounds,['4-2','4-3']);
assert.ok(smoke.shopThumbs>=1);
assert.deepEqual(smoke.spend,[['52 → 48','买后余额 52 → 48 金'],['5 → 4','常规利息 5 → 4 金，少 1 金']]);
assert.equal(smoke.selectedBudget,true);
assert.deepEqual(smoke.railStats,['4-2','7','52','73']);
for(const key of ['holdBudget','railStatsFit','oneCoach','modeRestored','dragRestored','pinIdle','pinStale','pinResume'])assert.equal(smoke[key],true,key);
assert.equal(smoke.preferred,'4558');
assert.deepEqual(smoke.vitals,['4-3','7','52','73']);
assert.equal(smoke.taskRecap,true);
for (const key of ['actionFits','actionLast','recap','pinLive'])assert.equal(smoke[key],true,key);
assert.equal(smoke.heldHistory,true);
assert.equal(smoke.resumed,true);
assert.equal(smoke.directSettings,true);
assert.equal(smoke.newGame,true);
assert.equal(smoke.gameExit,true);
assert.equal(smoke.replayPreview,true);
assert.equal(smoke.historyBounded,true);
for(const key of ['mergedBudget','localBudget','noExtraReview'])assert.equal(smoke[key],true,key);
assert.match(smoke.budget,/凯尔.*48/);
for(const field of ['coachNormal','coachWide','coachNarrow']){
  const layout=smoke[field];
  const label=field+' '+JSON.stringify(layout);
  assert.ok(layout.fits&&layout.costRow&&layout.icons,label);
  // Reserve at least 345 px for the live tools. The coach gets about 60%
  // of the workspace even when the window expands to a full 2K desktop.
  assert.ok(layout.width>=layout.viewport*.56&&layout.width<=layout.viewport*.62,label);
  assert.ok(layout.center>=345&&layout.width>layout.center,label);
  assert.ok(layout.inset>=0&&layout.inset<=18,label);
  assert.ok(Math.abs(layout.inset+layout.width+layout.center-layout.viewport)<=2,label);
}
assert.ok(smoke.coachWide.width>=smoke.coachNormal.width);
for(const field of ['meterHint','historyHeld','jumpBack','briefReview','briefBuy','briefStale','briefOpening','briefForecast','briefRevised','briefBank'])
  assert.equal(smoke[field],true,field);
assert.deepEqual(smoke.fits,[true,true,true,true,true]);
for(const key of ['guideCatalog','guideSearch','strictSplit','seaRoster','heldLevel','asheSeen','seaPath','seaHold','seaFinish','seaFlex','rosterGear','routeCatalog','roleFaces','liveRoute','strategyCatalog','strategySearch','strategyMatch','nativePlan','tacticFaces','tacticBudget','tacticItems','tacticHint','tacticDetails','tacticFonts','tacticFits','suppressSwap'])assert.equal(smoke[key],true,key);
for(const key of ['teamStale','teamOffered','teamSkip','teamExpired','teamSingle','teamShopChanged','teamChosen'])assert.equal(smoke[key],true,key);
assert.ok(smoke.matchLockOffer.width>=800);
for(const key of ['readOnlyHints','budgetSimulation','autoPick','autoScout','draftMode','summaries','purge','matchRefresh','oneRival','matchPivotOffer','matchSwitch','matchUnlock','matchEnter','matchLock','matchChoices','matchTaken','matchBrowse','matchReturn','codeBeforeMatch','codeFits','codeLock','codeInvalid','codeBatch','codeSwap','codeRejectBoard','codeScan','codeCarry','codeCustom','codeSeparate','codeRemember','codeForget','matchReset','matchPaused','idle','noPrematch','previewLocal','clipThumbs','clipEdit','previewClosed','readFirst','comparing','done','paused','cleared'])assert.equal(smoke[key],true,key);
assert.equal(smoke.demoRemoved,true);
assert.equal(smoke.gearPlus,smoke.gear+1);assert.equal(smoke.rivalCount,1);
assert.equal(smoke.hex,3);assert.equal(smoke.gold,37);
assert.ok(smoke.lookups>=4);assert.ok(smoke.configVisible);
for(const key of ['scoutSeparated','stayMain','automatic','noFunds','seenOnce','deduped','noStale','second'])assert.equal(smoke[key],true,key);
assert.equal(smoke.previewCount,3);
assert.equal(smoke.board.frame.pc,true);
for(const [key,client,content] of [
  ['boardHD',[1366,768],[0,0,1366,768]],
  ['boardLetter',[1920,1200],[0,60,1920,1080]],
  ['boardNative',[1920,1200],[0,0,1920,1200]],
  ['boardPillar',[2304,1080],[192,0,1920,1080]],
]){
  const shot=smoke[key], {crop}=shot;
  assert.deepEqual([shot.width,shot.height],client,key);
  assert.equal(shot.fixture,smoke.board.fixture,key);
  assert.deepEqual(crop.content,content,key);
  const [x,y,w,h]=content, top=Math.floor(h*730/1000);
  assert.deepEqual(crop.shop,[x,y+top,w,h-top],key);
  assert.equal(crop.verified,!shot.fixture,key);
  assert.equal(crop.staleRejected,!shot.fixture,key);
}
for(const key of ['watch','overlayOff','overlayOn','hudMain','hudRestored','seasonGuard','horizon','shopStale','combatIdle'])assert.equal(smoke[key],true,key);
assert.deepEqual(smoke.board.quick,{ids:['4569','4558','2557','2550','3552'],pc:true,gold:52});
const hud=smoke.board.hud;
assert.ok(hud.mousePass&&hud.toggle&&hud.noActivate&&hud.hidden&&hud.aligned&&hud.blended,JSON.stringify(hud));
assert.deepEqual(hud.centers,[449,555]);
assert.equal(smoke.slimHud,true);
assert.equal(hud.plans,3);
assert.equal(hud.missions,5);
assert.ok(fs.statSync(output('hud-missions.png')).size>16000);
assert.deepEqual(hud.fonts,[true,true]);
assert.equal(smoke.railFonts,true);
assert.equal(smoke.typePreference,true);
assert.equal(smoke.unifiedFonts,true);
assert.equal(smoke.motionRestored,true);
assert.equal(smoke.motionFeedback,true);
assert.equal(smoke.pcPlate,true,JSON.stringify(hud));
assert.deepEqual(hud.caption,[401,106]);
assert.deepEqual(hud.alpha,[255,255,255],'text background stays opaque across hover and exit');
assert.ok(hud.rimAlpha?.[0]>0&&hud.rimAlpha[0]<255,'idle rim is translucent');
assert.deepEqual(hud.rimAlpha,[hud.rimAlpha[0],255,hud.rimAlpha[0]],'hover deepens the rim and exit restores it');
assert.equal(smoke.hudHelp,true,'settings describe the opaque text area and click-through behavior');
assert.ok(smoke.hudInteraction&&hud.dragged,JSON.stringify(hud));
assert.ok(hud.glass&&hud.mascot>=12,JSON.stringify(hud));
assert.equal(hud.shopHeight,42,'2K shop artwork ends just above the native card rail');
if(hud.foreground)assert.equal(hud.hitTest,3);
assert.deepEqual(smoke.board.frame.economy,{gold:52,hp:73,level:7,xp:[24,48],timer:19});
assert.equal(smoke.board.frame.round,'4-2');
assert.equal(smoke.started,true);assert.equal(smoke.stopped,true);
assert.equal(smoke.noHints,true);
assert.equal(smoke.noHelpHints,true);
assert.equal(smoke.coachHomeLayout,true);
assert.deepEqual(smoke.tabLabels,['对局','阵容库','复盘']);
assert.ok(smoke.libraryView.width>=800);
// Smoke resizes in logical pixels. WGC captures physical pixels at the desktop DPI.
for(const key of ['librarySmall','reviewSmall']){
  assert.equal(smoke[key].width,smoke.aboutSmall.width,key);
  assert.equal(smoke[key].height,smoke.aboutSmall.height,key);
}
for(const field of ['libraryFull','libraryMerged','reviewFull','tabHistory','libraryReturn','librarySettlement','guideReturn','reviewReading','matchReturnLive','reviewLayout','reviewControls','reviewRank'])assert.equal(smoke[field],true,field);
assert.match(smoke.emptyMessage,/剪贴板里没有图片/);
assert.match(smoke.badImageMessage,/未识别到棋盘/);
assert.match(smoke.goodMessage,/已从剪贴板导入/);
assert.equal(smoke.keptLive,true);
assert.equal(smoke.imported.source,'clipboard');
assert.ok(smoke.previewPrevious&&smoke.previewFollow,'clipboard updates the automatic recommendation');
assert.doesNotMatch(fs.readFileSync(path.join(root,'src-tauri/Cargo.lock'),'utf8'),/name = "(tauri-plugin-global-shortcut|global-hotkey)"/);
assert.equal(smoke.caption,3);
assert.equal(smoke.draggable,'deep');
assert.equal(smoke.captionVisible,true);
assert.equal(smoke.captionControls,true,'title bar targets stay reachable at the window edge');
assert.equal(smoke.libraryPickers,true,'native selectors stay aligned across filters and sizes');
assert.equal(smoke.captionAfterPin,true);
assert.equal(smoke.decoration,'false');
assert.equal(smoke.minimized,'true');
assert.deepEqual(smoke.maximized.slice(0,2),[true,'还原']);
assert.deepEqual(smoke.restoredSize,[...smoke.initial,'最大化']);
assert.equal(smoke.escape,true);
assert.equal(smoke.reason,true);
for(const label of ['本地推算','对局样本'])assert.ok(smoke.origins.includes(label));
if(live.set===19){
  assert.ok(live.heroes.filter(h=>h.unlock).length>=32);
  assert.equal(smoke.heroGate,true);assert.equal(smoke.guideRules,true);
  for(const key of ['visualPlan','expandedPlan','singleBuy','mergeReady','noShopMerge'])assert.equal(smoke[key],true,key);
  for(const key of ['panelRead','panelHidden','panelFull','panelDone','panelUndo','specificPlan','planGlass','planNarrow','planHero','ordinaryRefresh','taskRecruit'])assert.equal(smoke[key],true,key);
}
if(smoke.initial[0]>=1032&&smoke.initial[1]===815)assert.ok(smoke.visibleRows>=2);
assert.deepEqual(smoke.initial,smoke.expanded.slice(0,2));
assert.ok(smoke.sharedLineup.width>=800);
for(const k of ['posterEntry','posterLocal','posterSelect','posterNarrow','posterConsent','posterReject','posterSync','posterAI','posterDraft','posterSave','posterCancel'])assert.equal(smoke[k],true,k);
for(const k of ['posterImport','posterSmall','myRosters','rosterPanel','rosterEdit','rosterBoard','scanTarget','markerTurn','rosterLocked'])assert.ok(smoke[k].width>=800,k);
for(const k of ['rosterReject','rosterSave','rosterList','rosterGuide','rosterBoardFits','rosterEditSaved','rosterTarget','editLocked','applyEdited','copyRoster','mainListReady','rosterRemove','rosterPin','rosterCreate','formationEditor','formationSplit','rosterUnpin','rosterNoRestore','rosterReload','rosterFile'])assert.equal(smoke[k],true,k);
for(const k of ['targetSmall','targetUnpinned','targetArmed','targetWait','targetFold',
  'targetApplied','targetFollows','targetQuest','targetPending','targetCompleted','targetAgain','targetOverride','targetTimeout','targetDirect','targetPaused'])assert.equal(smoke[k],true,k);
assert.equal(smoke.board.width,2560);assert.equal(smoke.board.height,1440);
assert.equal(smoke.board.frame.match,true);assert.equal(smoke.recommendation,'五杀摇滚');
assert.equal(smoke.imported.title,smoke.recommendation);assert.equal(smoke.six,6);
const website=live.comps.filter(c=>!c.conditions.length&&c.sampleCount>=(live.rankMinSample??50)).sort((a,b)=>b.pickRate-a.pickRate).slice(0,10);
assert.equal(smoke.loaded,website.length);
assert.deepEqual(smoke.boardOrder,website.map(c=>c.compId));
assert.equal(smoke.library,live.comps.length);assert.equal(smoke.noCode,live.comps.filter(c=>!c.gameCode).length);
assert.ok(smoke.portraits>0 && smoke.choices>0 && smoke.steps>0);
assert.equal(smoke.search,1);assert.equal(smoke.manual,'五杀摇滚');
const ids=new Set(live.heroes.map(h=>h.id));
for(const c of live.comps){
  const profile=engine.profile(c),roster=profile.team.map(h=>h.heroId);
  assert.ok(profile.lead&&ids.has(profile.lead.heroId),c.name);
  const roles=[profile.lead,profile.front,profile.support].filter(Boolean).map(h=>h.heroId);
  assert.equal(roles.length,new Set(roles).size,c.name);
  const carry=roles[0],gear=c.equips?.find(g=>g.heroId===carry);
  // Check early play across the catalogue, including reroll comps whose
  // intended search level may already be the current level.
  for(const [level,gold,xp] of [[4,9,[0,12]],[5,0,[2,20]],[5,20,[2,20]],[6,48,[12,20]],[7,52,null]]){
    const b={round:level<=5?'2-3':'3-2',economy:{level,gold,xp,hp:90},lock:c.compId,
      units:[],pieces:[],choices:[],confirmed:[],traits:{},augments:[],items:[],shop:[],rivals:[]};
    Object.assign(b,season.inspect(live,b));
    const rows=engine.rank(live,b),r=rows[0],route=engine.route(b,r,rows),stage=engine.transition(live,b,r);
    const recruits=engine.recruits(live,b,r,stage,route);
    const play=playbook.plan(live,b,r,rows,stage,route,[],[],new Set(),null,recruits);
    const pace=playbook.hudPlan(live,{b,r,play})?.pace;
    if(play.tempo.roll)assert.ok(play.tempo.roll.level<=level+1,c.name);
    if(pace?.kind==='level'||pace?.kind==='later')assert.equal(pace.level,level+1,c.name);
    if(pace?.seek)assert.equal(pace.when,level+1,c.name);
    if(pace?.kind==='save'){
      assert.equal(pace.at,(Math.floor(gold/10)+1)*10,c.name);
      assert.ok(pace.at<=50&&pace.at<play.tempo.upgrade.threshold&&!play.timing.max&&!play.timing.level,c.name);
    }
    const rates=engine.shopRates(live,level);
    if(rates&&level+1<route.target)for(const id of play.transition.find)
      assert.ok(rates[live.heroes.find(h=>h.id===id).price-1]>0,c.name);
  }
  for(const level of [5,7,8,9]){
    const b={round:'4-2',economy:{level,hp:level===7?27:74,gold:level===5?null:63,xp:[0,32]},
      units:[carry],pieces:[[carry,null,1,310,490,96]],lock:c.compId,traits:{},augments:[],tasks:{},choices:[],
      shop:level===5?[carry]:level===8?[roles[1]||carry]:[],items:gear?[gear.equipId]:[],
      rivals:level===9?[{observed:'4-1',units:[carry],copies:{[carry]:6},id:c.compId}]:[]};
    const rows=engine.rank(live,b),r=rows[0];
    assert.equal(r.c.compId,c.compId);
    const route=engine.route(b,r,rows),stage=engine.transition(live,b,r);
    const recruits=engine.recruits(live,b,r,stage,route);
    r.offer=engine.shopOffer(recruits.filter(h=>b.shop.includes(h.heroId)),b.economy.gold);
    const play=playbook.plan(live,b,r,rows,stage,route,[],[],new Set(),null,recruits);
    const valid=id=>!id||roster.includes(id);
    assert.ok([play.adapt.seek,play.adapt.focus,play.adapt.front,play.adapt.support].every(valid),c.name);
    assert.ok(recruits.every(h=>roster.includes(h.heroId)||stage?.ids.includes(h.heroId)),c.name);
    assert.equal(route.plan.byId.get(carry).copies,1,c.name);
    if(level===9)assert.equal(route.plan.byId.get(carry).contested,true,c.name);
    if(b.economy.gold==null||r.offer?.budget)assert.ok(!play.timing.max&&!play.timing.level,c.name);
    if(play.timing.max)assert.equal(play.timing.keep,b.economy.gold-2*play.timing.max,c.name);
  }
  for(const h of engine.playable(c))assert.ok(ids.has(h.heroId));
  for(const stage of c.steps)for(const plan of stage.builds)
    for(const h of plan.heroes)assert.ok(ids.has(h.heroBaseId));
}
const expected=['6护卫','五杀摇滚','高能流行'];
for(const width of [1280,1920,2560])for(let i=0;i<4;i++){
  const frame=read('.work/rust-'+width+'-'+i+'.json');
  if(i===3){assert.equal(frame.match,false);continue;}
  const picks=engine.rank(live,frame);
  assert.equal(picks[0].c.name,expected[i]);
  assert.equal(picks.length,live.comps.length);
  assert.ok(picks[0].matched.every(h=>frame.units.includes(h.heroId)));
  assert.ok(picks[0].buying.every(h=>!frame.units.includes(h.heroId)&&frame.shop.includes(h.heroId)));
  const state=engine.stabilize(null,frame,10000);
  assert.equal(engine.stabilize(state,null,10100).held,true);
  assert.equal(engine.stabilize(state,null,17500),null);
}
const {choice,bench,steps}=smoke.markerTools;
assert.equal(smoke.markerTools.clean,true);
assert.deepEqual(steps,[true,true,true,true],'new marker tools must reach the loopback model');
for(const marker of [choice,bench]){
  assert.ok(marker.request&&marker.candidate&&marker.tool&&marker.outcome==='model'&&marker.calls===2,JSON.stringify(marker));
}
assert.deepEqual(choice.mark,{kind:'augment',id:'30665',slot:3});
assert.match(choice.line,/第 3 项 · 甜点/);
assert.deepEqual(bench.mark,{kind:'bench',id:'1558'});
assert.match(bench.line,/备战席 3 · 保留/);
const toolCount=new Set([...smoke.rig.replies.flatMap(r=>r.tools),'compare_plans',...choice.tools,...bench.tools]).size;
console.log('PASS • glass + reload, '+toolCount+' Rig tools, 2+1, 2+2+1+2 and 2 plan comparison plus 2+2 marker loopback requests, 9 matches, 3 non-matches, '+(smoke.board.fixture?'2K fixture (no WGC)':'2K capture')+', clipboard, linked shop, board and bench, no global shortcuts');

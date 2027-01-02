'use strict';
const $=s=>document.querySelector(s);
const $$=s=>[...document.querySelectorAll(s)];
const E=Engine;
const esc=v=>String(v??'').replace(/[&<>"']/g,ch=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[ch]));
const icon=Actions.icon;
$$('i[data-icon]').forEach(el=>el.outerHTML=icon(el.dataset.icon,!!el.closest('label,button')));
Actions.install();
const action=(type,glyph,name,id='',cls='',count,caption)=>Actions.button(
  'class="'+cls+'" data-do="'+type+'" data-id="'+esc(id)+'"',glyph,name,count,caption);
const native=window.__TAURI__;
if(native){
  const frame=native.window.getCurrentWindow();
  const buttons=$('.windowButtons');
  const max=$('#maxWindow');
  const maximizeGlyph=max.innerHTML;
  const restoreGlyph='<svg aria-hidden="true" viewBox="0 0 16 16"><path d="M5.5 5V4a2 2 0 0 1 2-2H12a2 2 0 0 1 2 2v4.5a2 2 0 0 1-2 2h-1"/><rect x="2" y="5" width="9" height="9" rx="2"/></svg>';
  buttons.hidden=false;
  async function updateCaption(){
    const maximized=await frame.isMaximized();
    const label=maximized?'还原':'最大化';
    if(max.getAttribute('aria-label')===label)return;
    max.setAttribute('aria-label',label);
    max.innerHTML=maximized?restoreGlyph:maximizeGlyph;
  }
  const failed=e=>toast('窗口操作失败 · '+String(e));
  $('#minWindow').onclick=()=>frame.minimize().catch(failed);
  max.onclick=()=>frame.toggleMaximize().then(updateCaption).catch(failed);
  $('#closeWindow').onclick=()=>frame.close().catch(failed);
  frame.onCloseRequested(async event=>{
    while(RosterFile.pending){
      if(!await RosterFile.flush()){event.preventDefault();break;}
    }
  }).catch(failed);
  let resizeTimer;
  window.addEventListener('resize',()=>{
    clearTimeout(resizeTimer);
    resizeTimer=setTimeout(()=>updateCaption().catch(failed),100);
  });
  updateCaption().catch(failed);
}
const send=(type,data={},onError=e=>toast(String(e)))=>{
  if(native)return native.core.invoke('dispatch',{msg:{type,...data}}).catch(onError);
  window.chrome.webview.postMessage({type,...data});
};
// Keep the app loaded even if the first library sync has not finished.
$('.dataCredits').addEventListener('click',event=>{
  const link=event.target.closest('a');
  if(!link)return;
  event.preventDefault();
  send('source');
});
const empty=()=>({units:[],shop:[],traits:{}});
let db, mismatch=0, heroes={},traitMap={},items={},live=false,tab='live',source='',signal='',res='',interval=2,manual=empty(),auto=empty(),state=null;
let excluded=empty(),timer,picker='',cost=0,artRev=0;
let result=[],hovered=false,started=false;
const alias={'阿卡丽·K/DA':'K/DA阿卡丽','阿卡丽·真实伤害':'真伤阿卡丽',烈娜塔戈拉斯克:'烈娜塔',努努和威朗普:'努努',莫德凯撒:'莫德凯撒',蒙多医生:'蒙多',弗拉基米尔:'吸血鬼',厄运小姐:'女枪'};
const short=n=>alias[n]||n;
const names=a=>a.map(h=>short(h.heroName)).join('、');
const accent=Array.from({length:16},(_,index)=>'var(--price-'+index+',var(--light))');
const num=x=>x.toLocaleString('zh-CN');
const baseImage=native?'http://portrait.localhost/':'img/';
const image=(type,id,cls='')=>'<img class="'+cls+'" draggable="false" src="'+baseImage+db.set+'-'+type+esc(id)+'.png?v='+artRev+'" alt="">';
document.addEventListener('error',e=>{if(e.target.tagName==='IMG'){e.target.hidden=true;}},true);
function refreshArt(batch){
  if(!Array.isArray(batch?.names)||!LibrarySync.artwork(batch))return;
  const keys=new Set(batch.names.filter(s=>typeof s==='string'&&s.startsWith(db.set+'-')&&/^\d{1,3}-[hti]\d{1,12}\.png$/.test(s)));
  if(!keys.size)return;
  artRev++;
  // Repaint only newly delivered assets. Keep the current selection, editor,
  // focused controls and scroll positions intact while the cache fills.
  for(const img of document.images){
    const src=img.getAttribute('src')||'';
    if(!src.startsWith(baseImage))continue;
    const file=src.slice(baseImage.length).split('?')[0];
    if(!keys.has(file))continue;
    img.hidden=false;
    img.src=baseImage+file+'?v='+artRev;
  }
}
function toast(text){
  clearTimeout(timer);
  const el=$('#toast');
  (document.querySelector(':popover-open')||($('#dialog').open?$('#dialog'):document.body)).append(el);
  el.textContent=text;el.hidden=false;
  Motion.enter(el,0,8);
  timer=setTimeout(()=>el.hidden=true,2850);
}
function boardNow(){
  const b=empty();
  b.units=E.unique([...manual.units,...auto.units.filter(id=>!excluded.units.includes(id))]).filter(id=>heroes[id]);
  b.shop=auto.shop.filter(id=>heroes[id]&&!excluded.shop.includes(id));
  b.traits={...Object.fromEntries(Object.entries(auto.traits).filter(([t])=>!excluded.traits[t])),...manual.traits};
  return Coach.merge(b);
}
function hasBoard(b){return !!(b.units.length||Object.keys(b.traits).length||b.items?.length||b.augments?.length||b.lock);}
function setStatus(){
  $('#mode').textContent=source==='replay'?'回放预览':live?'自动识别 · '+interval+' 秒':source==='paused'?'已暂停':'本地预览';
  $('#resolution').textContent=res;
  const waiting=signal==='等待金铲铲 PC 版启动'||signal==='等待金铲铲 PC 版游戏窗口';
  const note=TargetScan.pending?TargetScan.hint:!live||waiting||signal==='切回游戏后继续识别'?'':signal.replace(/^阵容详情 · /,'');
  $('#explain').textContent=note;
  $('#explain').hidden=!note||TargetScan.pending||signal.startsWith('阵容详情 · ');
  $('#start').classList.toggle('stop',live);
  Actions.set($('#start'),live?'pause':'play',live?'暂停识别':'恢复识别',live?'暂停':'恢复');
  $('#start').disabled=!db;
  for(const button of $$('#filters button'))button.disabled=!db;
}
function block(title,kind,content,placeholder){
  const control=action('pick',content?'edit':kind==='hero'?'unitAdd':'hexAdd',content?'编辑'+(kind==='hero'?'持有弈子':'棋盘羁绊'):placeholder,kind,content?'':'addPiece');
  return '<div class="block"><div class="label">'+title+control+'</div>'+
    (content?'<div class="chipwrap">'+content+'</div>':'')+'</div>';
}
function piece(type,id,graphic,label,badge='',cls=''){
  return '<button data-do="'+type+'" data-id="'+esc(id)+'" class="piece '+cls+'" aria-label="'+esc(label)+'">'+
    graphic+(badge?'<span aria-hidden="true">'+esc(badge)+'</span>':'')+'</button>';
}
function heroButton(id,content,cls='heroHit',label=''){
  return '<button class="'+cls+'" data-do="hero" data-id="'+esc(id)+'" aria-label="'+esc((label||heroes[id]?.name||'英雄')+' · 查看出装')+'">'+content+'</button>';
}
function boardPiece(h,shop=false,owned=false){
  const cls=shop?'store':manual.units.includes(h.id)?'picked':'';
  const change=shop&&owned?'<span class="pieceHave">✓</span>':action(shop?'buy':'unit',shop?'plus':'close',(shop?'加入持有 · ':'移除 · ')+h.name,h.id,'pieceChange');
  return '<div class="piece boardPiece '+cls+'">'+heroButton(h.id,image('h',h.id))+change+'</div>';
}
let previewDrawer=false,previewPieces=null;
function showBoard(open,temporary=false){
  previewDrawer=temporary;
  const toggle=$('#boardToggle');
  $('#boardDrawer').hidden=!open;
  toggle.setAttribute('aria-expanded',String(open));
  Actions.set(toggle,'board',open?'收起本局棋盘':'展开本局棋盘');
  Timeline.resized();
}
$('#boardToggle').onclick=()=>{
  const drawer=$('#boardDrawer');
  showBoard(drawer.hidden);
  if(!drawer.hidden)Motion.enter(drawer,0,-7);
};
$('#deskSummary').onclick=()=>$('#boardToggle').click();
function renderBoard(b){
  const faces=b.units.slice(0,5);
  $('#deskFaces').innerHTML=faces.map(id=>image('h',id)).join('')+(b.units.length>faces.length?'<small>+'+(b.units.length-faces.length)+'</small>':'');
  $('#deskSummary').title=b.units.map(id=>heroes[id].name).join('、');
  const traitChips=Object.entries(b.traits).map(([t,n])=>piece('remove-trait',t,
    traitMap[t]?image('t',traitMap[t].id,'traitIcon'):icon('hex'),'移除 '+t+(n?' · '+n+' 人':''),n,t in manual.traits?'picked':'')).join('');
  const unitChips=b.units.map(id=>boardPiece(heroes[id])).join('');
  const shop=b.shop.filter(id=>heroes[id]).map(id=>boardPiece(heroes[id],true,b.units.includes(id))).join('');
  const suggest=possible(b);
  // Show unidentified positions in a still image without adding them to held units.
  const crops=source==='clipboard'?(auto.pieces||[]):[];
  const unknown=crops.map((p,i)=>{
    if(p.name||!p.preview)return '';
    const where=p.slot==null?'场上':'备战席第 '+(p.slot+1)+' 格';
    return '<button class="cropCheck" data-coach="inspectCrop" data-id="'+i+'" aria-label="'+where+' · 核对弈子"><canvas width="40" height="48"></canvas></button>';
  }).join('');
  const field=crops.filter(p=>p.slot==null).length;
  const readings=Object.values(b.readings).filter(r=>r.source==='panel'&&(!r.done||r.fresh));
  const panel=readings.map(r=>{
    const title=short(heroes[r.id].name);
    const value=r.done?'已解锁':r.current+'/'+r.total;
    return '<div class="observedTask'+(r.stale?' stale':'')+'" data-do="hero" data-id="'+r.id+'">'+
      heroButton(r.id,image('h',r.id),'heroHit',title+' · '+value)+'<span>'+esc(title)+'</span>'+
      (r.stale?'<small>上次</small>':'')+'<b>'+value+'</b></div>';
  }).join('');
  $('#board').innerHTML=block('持有弈子'+(b.units.length?' · '+b.units.length:''),'hero',unitChips,'添加场上或备战席弈子')+
    (unknown?'<div class="block clipPositions"><div class="label">场上 '+field+' · 备战席 '+(crops.length-field)+'<small>待核对</small></div><div class="chipwrap">'+unknown+'</div></div>':'')+
    block('棋盘羁绊','trait',traitChips,'添加羁绊和人数')+
    (shop?'<div class="block"><div class="label">商店来牌</div><div class="chipwrap">'+shop+'</div></div>':'')+
    (panel?'<div class="block observedTasks"><div class="label">任务栏'+icon('scan')+'</div>'+panel+'</div>':'')+
    (suggest?'<details class="maybe"><summary>羁绊推测</summary><div class="chipwrap">'+suggest+'</div></details>':'');
  if(previewDrawer&&!unknown)showBoard(false);
  if(unknown&&previewPieces!==crops&&$('#boardDrawer').hidden)showBoard(true,true);
  previewPieces=unknown?crops:null;
  if(unknown)$$('.cropCheck').forEach(el=>Coach.drawPiece(el.firstElementChild,crops[+el.dataset.id]));
}
function possible(b){
  return E.possible(db.heroes,b)
    .map(h=>boardPiece(h,true)).join('');
}
function face(h,owned=false,buy=false,carry=false,pick=false){
  const id=h.heroId||h.id, name=h.heroName||h.name, unit=heroes[id];
  const label=name+' · '+h.price+' 费'+(unit?' · '+unit.traits.join(' / '):'')+(h.heroStarNum===3?' · 追三星':'')+(unit?.unlock?' · '+unit.unlock:'');
  const portrait='<div class="face" style="--price:'+accent[h.price]+'">'+image('h',id)+
    (carry?'<span class="badge" aria-label="主 C"></span>':'')+(owned?'<span class="tick">✓</span>':buy?'<span class="tick buy">+</span>':'')+'</div>';
  const picture=heroButton(id,portrait,'heroHit',label);
  const toggle=pick?action('unit',owned?'close':'plus',(owned?'移除 ':'添加 ')+name,id,'pickChange'):'';
  return '<div class="hero" data-do="hero" data-id="'+id+'">'+picture+toggle+'<div class="name '+(owned?'owned':'')+'">'+esc(short(name))+'</div></div>';
}
function traitsHTML(c,b,all=false){
  return '<div class="traits">'+c.traits.slice(0,all?99:4).map(t=>{
    const row=traitMap[t.name],interactive=all&&db.set===19&&row?.rule;
    const glyph=row?image('t',row.id,'traitIcon'):'';
    const control=interactive?'<button class="ruleIcon" aria-label="查看'+esc(t.name)+'机制">'+glyph+'</button>':glyph;
    const attrs=interactive?' data-do="rule" data-id="'+esc(row.id)+'"':'';
    return '<span class="'+(t.name in b.traits?'active':'')+'"'+attrs+'>'+control+esc((t.num||'')+' '+t.name)+'</span>';
  }).join('')+'</div>';
}
function stats(c){
  if(c.archive)return '<span class="smallnote">'+(c.archive.edited?'本机编辑':c.archive.portraits?'头像识别':'游戏识别')+' · '+esc(c.archive.version)+' · '+(c.archive.carry?(c.archive.estimated?'推测主 C ':'主 C ')+esc(c.heroes[0].heroName):'主 C 待核对')+'</span>';
  if(c.imported)return '<span class="smallnote">本局自选</span>';
  return '<div class="stats"><div class="stat">前四 <strong>'+c.top4Rate.toFixed(1)+'%</strong></div><div class="stat">登顶 <strong>'+c.topRate.toFixed(1)+'%</strong></div><div class="stat">均排 <strong>'+c.avgPlacement.toFixed(2)+'</strong></div></div>';
}
function requirements(c){return c.conditions.map(k=>db.hex[k.value]||k.tag||'特定强化符文').join('、');}
function headline(c,lead=false){
  const badge=c.archive?'<span class="customTag">自定义</span>':c.kind==='roster'?'<span class="customTag" title="对局统计阵容">统计</span>':'<span class="tier '+esc(c.tier)+'">'+esc(c.tier||'–')+'</span>';
  return '<div class="rtitle">'+badge+'<h2 title="'+esc(c.name)+'" class="'+(c.name.length>9?'long':'')+'">'+esc(c.name)+'</h2>'+
    (lead?'<span class="mini-tag">首选</span>':'')+(!c.imported&&Number.isFinite(c.sampleCount)&&c.sampleCount<50?'<span class="mini-tag low">小样本</span>':'')+'</div>';
}
function nextStep(r){
  const c=r.c;
  if(!r.hasBoard)return '主力 '+names((E.playable(c).some(E.core)?E.playable(c).filter(E.core):E.playable(c)).slice(0,2));
  if(!r.missing.length)return '已集齐目标弈子';
  if(r.offer)return r.offer.focus;
  return '关注 '+names(r.missing.slice(0,3));
}
function why(r,b,required){
  const c=r.c,missing=required.filter(k=>k.type==='hex');
  if(missing.length)return '<span style="color:var(--gold)">需强化 · '+esc(requirements({conditions:missing}))+'</span>';
  let lines=[];
  const key=E.playable(c).find(h=>h.isCarry);
  const gate=b.tasks?.[key?.heroId];
  if(gate&&!gate.ready)lines.push('<span class="gateHint">'+icon('lock')+esc(short(key.heroName))+' · '+esc(gate.label)+'</span>');
  if(required.some(k=>k.type!=='hex'))return '<span style="color:var(--gold)">需核对 · '+esc(requirements(c))+'</span>';
  if(r.contested.length)lines.push('<span class="warning">'+r.contested.length+' 家同行</span>');
  if(!lines.length&&r.gears.some(p=>p.type!=='part'))lines.push('<span class="held">装备契合</span>');
  if(r.hasBoard){
    let parts=[];
    if(r.matched.length)parts.push('已持有 '+r.matched.length+'/'+E.playable(c).length);
    if(!lines.length&&r.overlap.length)parts.push(r.overlap.slice(0,2).map(t=>esc(t.name)).join('、')+'契合');
    if(parts.length)lines.push('<span class="held">'+parts.join(' · ')+'</span>');
    else lines.push('暂无直接匹配');
    if(!gate||gate.ready||r.buying.length)lines.push('<span class="'+(r.buying.length?'buy':'')+'">'+esc(nextStep(r))+'</span>');
  }else{
    const carry=E.playable(c).find(h=>h.isCarry);
    if(c.imported)lines.push(esc(nextStep(r)));
    else lines.push((carry&&(!gate||gate.ready)?'主 C <em>'+esc(short(carry.heroName))+'</em>　':'')+
        (Number.isFinite(c.pickRate)?'出场率 '+c.pickRate.toFixed(2)+'　':'')+(Number.isFinite(c.sampleCount)?num(c.sampleCount)+' 个样本':''));
  }
  return lines.join('　');
}
function copyButton(c,primary=false){
  return c.gameCode?action('copy','copy','复制阵容码 · '+c.name,c.compId,primary?'primary':'copy',null,'复制阵容码'):
    Actions.button('class="copy" disabled','noCopy','暂无阵容码',null,'暂无阵容码');
}
function card(r,index,b){
  const c=r.c,game=tab==='live',lead=game&&index===0,local=!game&&c.archive;
  // Saved cards intentionally have no ranking. Public cards in the library
  // are ranked with an empty board, so read eligibility from the live board.
  const required=E.missingConditions(db,c,b),eligible=!required.length;
  const top=local?'<div class="rosterFlags">'+Roster.flags(c,true)+'</div>':stats(c);
  const hint=local?Roster.summary(c):(Mains.pinned(c)?'<b>固定主玩</b> ':r.exclusive?'<b>已选专属强化</b> ': '')+
    (game&&c.archive&&!r.hasBoard?c.heroes.length+' 人':why(r,b,required));
  const match=game?(Mains.pinned(c)&&!b.lock?'':Mains.fixButton(c))+
    (Coach.inGame()&&eligible?action('playComp',b.lock===c.compId?'check':'swords','本局使用 · '+c.name,c.compId,'outline',null,b.lock===c.compId?'本局已选':'本局使用'):''):'';
  const hasGuide=!game&&SeasonBook.guide(db,c);
  const detail=action('detail','book',game?'在阵容库查看详情':hasGuide?'查看 DataTFT 运营攻略与站位':'运营与站位',
    c.compId,'text',null,hasGuide?'攻略':'详情');
  const id=esc(c.compId);
  return '<article class="card'+(lead?' lead':'')+(local?' rosterRow'+(local.pinned?' pinned':''):'')+'" data-do="detail" data-id="'+id+'" data-comp="'+id+'" tabindex="0" aria-label="'+esc(c.name)+' 详情">'+
    '<div class="row">'+headline(c,lead&&r.hasBoard)+top+'</div>'+
    traitsHTML(c,b)+'<div class="lineup">'+E.playable(c).map(h=>face(h,b.units.includes(h.heroId),eligible&&b.shop.includes(h.heroId),h.isCarry)).join('')+'</div>'+
    '<div class="cta"><div class="hint">'+hint+'</div>'+match+detail+
    (local?Roster.actions(c):c.archive?'':copyButton(c,lead))+(game?Mains.orderButtons(c):'')+Mains.button(c)+'</div></article>';
}
function renderList(b,reset=false,localOnly=false){
  const pool=mismatch?null:Mains.rank(b);
  LiveDesk.update(pool,b);
  result=pool?.rows||[];
  const main=result[0]?.c;
  if(!b.lock&&main&&Mains.has(main))b.main=main.compId;
  else delete b.main;
  Coach.update(b,result,localOnly);
  if(tab==='review'){Journal.paint();return;}
  Guide.observe(b,result[0]);
  if(tab==='library'&&Guide.active())return;
  LiveDesk.renderShelf(()=>paintTeams(b,pool,reset),mismatch);
}
function guideChanges(teams,diagram=false){
  if(!teams?.length)return;
  // Loading a diagram may introduce an opening board or usual augments.
  // A paragraph-only update cannot change ranking or grant an action.
  if(diagram){
    if(Coach.current()?.r.c===teams[0])renderList(boardNow(),false,true);
    else if(tab==='library'&&!Guide.active())paintTeams(boardNow(),null,false);
  }else{
    Coach.guidesChanged(teams);
    if(tab==='library'&&!Guide.active()){
      const ids=new Set(teams.map(c=>c.compId));
      for(const row of $$('#list article[data-comp]')){
        if(!ids.has(row.dataset.comp))continue;
        const detail=row.querySelector('button[data-do="detail"]');
        if(detail)Actions.set(detail,'book','查看 DataTFT 运营攻略与站位','攻略');
      }
    }
  }
  Guide.guidesChanged(teams,diagram);
}
function paintTeams(b,pool,reset){
  const list=$('#list'),top=reset?0:list.scrollTop;
  const isLib=tab==='library';
  let rows=pool?.visible||[],filters='';
  if(isLib){
    const query=$('#search').value.trim().toLowerCase(),filter=$('#libraryFilter').value;
    const selector=$('#sort');
    const mine=filter==='mine';
    if(mine!==selector.disabled){
      if(mine)selector.dataset.previous=selector.value;
      selector.disabled=mine;
      selector.options[0].textContent=mine?'置顶优先':'综合排序';
      selector.value=mine?'fit':selector.dataset.previous||'fit';
    }
    const sort=selector.value;
    const ranked=mine?[]:E.rank(db,empty(),{sort}).filter(r=>TeamLibrary.matches(r.c,query,heroes,short));
    const saved=['all','mine','other'].includes(filter)?Roster.search(query):[];
    rows=TeamLibrary.merge(ranked,saved,filter,sort);
    const count=rows.length+' 套';
    if($('#libraryCount').textContent!==count)$('#libraryCount').textContent=count;
    if(!Guide.active()&&!Settings.visible()&&rows.some(r=>r.c.archive))$('nav [data-id="library"]').classList.remove('rosterNew');
    if(Roster.problem)filters='<p class="smallnote" role="alert">'+esc(Roster.problem)+'</p>';
  }else if(pool&&tab==='live'){
    $('#title').textContent='主玩阵容';
    $('#sub').textContent=pool.selected.length+' 套 · '+(b.lock?'本局已锁定':pool.only?'固定主玩':'教练自动选阵');
    const hot=pool.fallback&&!b.lock;
    filters='<div class="mainIntro">'+icon(b.lock||pool.only?'lock':hot?'library':'spark')+'<div><b>'+
      (b.lock?'本局使用 · '+esc(pool.rows[0]?.c.name):pool.only?'只玩 · '+esc(pool.only.name):hot?pool.selected.length?'等待专属强化':'从这里选出你常玩的阵容':'按局势自动选阵')+
      '</b><small>'+(b.lock?'本局结束后恢复主玩设置':pool.only?'跨局保留，点「取消固定」恢复自动选阵':hot?'暂用热门阵容，点「加入主玩」添加':'综合来牌、装备、血量、经济与同行，已选专属强化单独考虑')+'</small></div>'+
      (pool.only&&!b.lock?Mains.fixButton(pool.only):action('showLibrary','library','从阵容库添加主玩','','text',null,'选阵容'))+'</div>'+
      Mains.pending(pool.unavailable)+
      (hot?'<div class="poolSection">热门备选</div>':'');
  }
  if(!isLib&&state?.held)filters+='<div class="noticebar">当前画面不完整，暂时保留最近一次识别。</div>';
  if(mismatch&&!isLib){
    $('#title').textContent='已暂停推荐';
    $('#sub').textContent='当前阵容库 S'+db.set;
  }
  const html=mismatch&&!isLib?'<div class="blank"><h2>疑似 S'+mismatch+' 对局</h2>读到 S'+db.set+' 羁绊后自动恢复</div>':filters+(rows.length?'<div class="cards">'+rows.map((r,i)=>card(r,i,b)).join('')+'</div>':'<div class="blank"><h2>未找到阵容</h2>换个弈子名，或调整筛选条件</div>');
  if(list._html!==html){
    const expanded=!reset&&!!list.querySelector('.mainUpdates[open]');
    list.innerHTML=html;list._html=html;
    if(expanded)list.querySelector('.mainUpdates')?.setAttribute('open','');
    list.scrollTop=top;
  }
}
let lastBoard='';
function render(reset=false){
  if(!db){setStatus();return;}
  const b=boardNow();
  // A countdown tick alone should not repaint the board. Crossing an action
  // cutoff must still withdraw a late roll or a pending remote comparison.
  const seconds=b.economy.timer;
  const band=Number.isInteger(seconds)&&seconds>=0&&seconds<=90?(seconds<2?1:seconds<5?4:seconds<=8?8:seconds<12?11:90):null;
  const key=JSON.stringify([{...b,tasks:undefined,tours:undefined,economy:{...b.economy,timer:band}},manual,tab,source,signal,TargetScan.hint,live,res,interval,mismatch,state?.held,artRev]);
  if(!reset&&lastBoard===key){Coach.tick();return;}
  lastBoard=key;
  Timeline.preserveHistory();
  setStatus();renderBoard(b);
  renderList(b,reset);
}

const dialog=$('#dialog'),modal=$('#modal');
function showModal(html){
  LiveDesk.beforeDialog();
  modal.innerHTML=html;
  const heading=modal.querySelector('h2');
  heading.id='modalHeading';
  heading.tabIndex=-1;
  heading.autofocus=true;
  if(!dialog.open){
    $('#shade').hidden=false;
    // Keep the native window controls accessible while reading a guide.
    $$('main,footer,header nav,header .tools').forEach(el=>el.inert=true);
    dialog.show();
    Motion.enter(dialog);
  }
  dialog.scrollTop=0;
}
function closeModal(force=false){
  if(!dialog.open)return;
  if(Guide.returnToPicker()&&force!==true)return;
  const edited=!!picker;
  $$('main,footer,header nav,header .tools').forEach(el=>el.inert=false);
  $('#shade').hidden=true;
  dialog.close();
  picker='';document.body.append($('#toast'));
  if(edited&&force!==true)Guide.observe(boardNow(),result[0]);
  LiveDesk.afterDialog();
}
$('#shade').onclick=closeModal;
document.addEventListener('keydown',event=>{
  if(event.key!=='Escape'||event.isComposing||event.defaultPrevented)return;
  // A customizable native picker dispatches Escape inside the document.
  // Let it dismiss its own list before the surrounding page or dialog.
  if(CSS.supports('selector(select:open)')&&document.querySelector('select:open'))return;
  if(document.querySelector(':popover-open')||$('#posterDialog').open)return;
  if(event.target.id==='lookup'&&event.target.value)return;
  if(dialog.open){event.preventDefault();closeModal();}
  else if(Settings.visible()){event.preventDefault();Settings.close();}
  else if(tab==='library'&&Guide.active()){event.preventDefault();Guide.back();}
});
const closeBtn=action('close','close','关闭','','icon');
function pick(kind){
  picker=kind;cost=0;
  showModal('<div class="popupTitle"><h2>'+(kind==='hero'?'持有弈子':'棋盘羁绊')+'</h2><span class="smallnote" id="pickerCount"></span>'+action('close','check','完成','','primary')+'</div>'+
    '<div class="costs"><input id="pickerInput" maxlength="32" placeholder="'+(kind==='hero'?'输入名称、别名或羁绊':'搜索羁绊')+'">'+(kind==='hero'?E.priceFilters(db.heroes).map(n=>action('cost',n?'coins':'grid',n?n+' 费':'全部费用',n,'filter',n||null,n?undefined:'全部')).join(''):'')+'</div><div id="choices"></div>');
  $('#pickerInput').oninput=drawPicker;drawPicker();$('#pickerInput').focus();
}
function drawPicker(){
  const b=boardNow(),query=$('#pickerInput').value.trim().toLowerCase();
  const hero=picker==='hero';
  $('#pickerCount').textContent='已选 '+(hero?b.units.length:Object.keys(b.traits).length);
  $$('[data-do="cost"]').forEach(e=>e.classList.toggle('active',Number(e.dataset.id)===cost));
  const all=hero?db.heroes.filter(h=>(!cost||h.price===cost)&&[h.name,...h.aliases,...(h.formLabels||[]),short(h.name),...h.traits].some(n=>n.toLowerCase().includes(query)))
    :db.traits.filter(t=>t.name.toLowerCase().includes(query));
  $('#choices').innerHTML=all.length?'<div class="'+(hero?'pickWrap':'traitPicker')+'">'+all.map(h=>{
    if(hero)return face(h,b.units.includes(h.id),false,false,true);
    const has=h.name in b.traits;
    return '<div class="choice '+(has?'active':'')+'"><button data-do="trait" data-id="'+esc(h.name)+'" aria-label="'+esc((has?'移除 ':'添加 ')+h.name)+'">'+image('t',h.id,'traitIcon')+'</button><span>'+esc(h.name)+'</span>'+
      (has?'<select title="当前人数" data-trait="'+esc(h.name)+'">'+Array.from({length:16},(_,i)=>'<option value="'+i+'" '+(b.traits[h.name]===i?'selected':'')+'>'+(i||'未知')+'</option>').join('')+'</select>':'')+'</div>';
  }).join('')+'</div>':'<div class="blank">没有找到，请换个关键词</div>';
}
function toggleUnit(id,onlyAdd=false){
  if(!heroes[id])return;
  if(boardNow().units.includes(id)&&!onlyAdd){
    manual.units=manual.units.filter(k=>k!==id);excluded.units=E.unique([...excluded.units,id]);
  }else{
    manual.units=E.unique([...manual.units,id]);excluded.units=excluded.units.filter(k=>k!==id);
  }
  render(true);if(picker)drawPicker();
}
function toggleTrait(name){
  if(name in boardNow().traits){delete manual.traits[name];excluded.traits[name]=true;}
  else {manual.traits[name]=traitMap[name].num||1;delete excluded.traits[name];}
  render(true);if(picker)drawPicker();
}
function clearBoard(libraryChanged=false){
  TargetScan.cancel();
  Lineup.reset();
  Guide.reset(libraryChanged);
  listOffsets.live=0;
  Coach.reset();
  mismatch=0;manual=empty();auto=empty();excluded=empty();state=null;signal='';source='';res='';
}
const listOffsets={live:0,library:0};
function showTab(id){
  const returning=Settings.visible()&&tab===id;
  Settings.close();
  if(returning)return;
  if(Guide.active()&&tab===id){if(id==='library')Guide.back();return;}
  if(id===tab)return;
  const previousTab=$('header nav .on');
  if(tab!=='review')listOffsets[tab]=Guide.suspend();
  if(tab==='live')Lineup.close();
  tab=id;
  LiveDesk.section();
  // Only the match view shares its space with the coach. Keep its DOM and
  // session alive while browsing the library or reading a review.
  Timeline.setVisible(tab==='live');
  if(id==='library'&&$('nav [data-id="library"]').classList.contains('rosterNew')){
    Guide.clearLibraryView();resetLibrary();
  }
  $('#review').hidden=tab!=='review';
  $('#heading').hidden=$('#list').hidden=tab==='review';
  if(tab==='review')Journal.paint(true);
  $$('[data-do="tab"]').forEach(el=>{
    const selected=el.dataset.id===tab;
    el.classList.toggle('on',selected);
    if(selected)el.setAttribute('aria-current','page');else el.removeAttribute('aria-current');
  });
  render(true);
  if(tab!=='review'&&!Guide.active())$('#list').scrollTop=listOffsets[tab];
  if(tab==='live')Timeline.resized();
  Motion.navigate(previousTab,$('header nav .on'));
}
function resetLibrary(filter='all'){
  $('#libraryFilter').value=filter;
  $('#search').value='';
  listOffsets.library=0;
}
function showSavedRoster(id){
  if(tab!=='library')return;
  if(Guide.active()){renderList(boardNow());return;}
  const findCard=()=>$('#list .rosterRow[data-id="'+CSS.escape(id)+'"]');
  // Don't discard an active search if the new record is already visible.
  renderList(boardNow());
  if(!findCard()){
    resetLibrary();
    updateLibrary();
  }
  const saved=findCard();
  saved?.scrollIntoView({block:'nearest'});
  saved?.focus({preventScroll:true});
}
function start(){
  if(!db)return;
  auto=empty();state=null;signal='';res='';
  send('start');
  if(tab!=='live')showTab('live');else render(true);
}
document.addEventListener('click',e=>{
  const el=e.target.closest('[data-do]');if(!el||el.disabled)return;
  const action=el.dataset.do,id=el.dataset.id;
  if(!db&&!['sync','settings','tab','source','close','hud'].includes(action))return;
  switch(action){
    case 'rosterStage':Roster.showStage(+id);break;
    case 'mainToggle':Sounds.play(Mains.change(id,'toggle',el));break;
    case 'mainFix':Sounds.play(Mains.change(id,'fix',el));break;
    case 'replaceMain':Sounds.play(Mains.replaceMain(el));break;
    case 'mainMove':Mains.move(id,Number(el.dataset.dir),el);break;
    case 'openMains':case 'closeMains':LiveDesk.toggle();break;
    case 'showMine':case 'showLibrary':
      Guide.clearLibraryView();
      resetLibrary(action==='showMine'?'mine':'all');
      $('nav [data-id="library"]').classList.remove('rosterNew');
      showTab('library');break;
    case 'importPoster':LiveDesk.hide();Poster.open();break;
    case 'newRoster':case 'buildTeam':case 'starRoster':case 'pinRoster':case 'useRoster':case 'editRoster':case 'deleteRoster':
      LiveDesk.hide();Roster.handle(action,id,el);break;
    case 'scanTarget':TargetScan.toggle();break;
    case 'importCode':TargetScan.cancel();Lineup.read();break;
    case 'forgetCode':Lineup.forget(el);break;
    case 'hud':$('#hudEnabled').click();break;
    case 'watch':Coach.toggleWatch(id,el);break;
    case 'settings':if(Settings.visible())Settings.close();else Settings.open();break;
    case 'tab':{
      const previous=tab;
      showTab(id);
      if(previous!==tab)Sounds.play('switch');
      break;
    }
    case 'live':TargetScan.cancel();if(live){stopSettlement();send('stop');}else start();break;
    case 'reviewTurn':Journal.select(+id,el.dataset.step);break;
    case 'reviewRank':ReviewRank.show();break;
    case 'clearReview':
      if(!el.dataset.yes){el.dataset.yes='1';Actions.set(el,'check','再次点击清除所有本机复盘和偏好','确认清空');Actions.hint(el,true);break;}
      Journal.clear();Journal.paint(true);break;
    case 'clear':Journal.finish();clearBoard();if(live)send('clearSession');render(true);break;
    case 'pick':pick(id);break;
    case 'unit':toggleUnit(id);break;
    case 'buy':toggleUnit(id,true);break;
    case 'remove-trait':case 'trait':toggleTrait(id);break;
    case 'cost':cost=Number(id);drawPicker();break;
    case 'close':closeModal();break;
    case 'playComp':LiveDesk.hide();Coach.select(id);break;
    case 'switchComp':case 'confirmTeam':case 'keepTeam':Coach.decideTeam(el,action!=='keepTeam');break;
    case 'detail':LiveDesk.openLibrary(id);break;
    case 'guideBack':Guide.back();break;
    case 'guideJump':Guide.jump();break;
    case 'rule':Guide.rule(id);break;
    case 'hero':Guide.hero(id,el.closest('[data-comp]')?.dataset.comp);break;
    case 'stage':case 'plan':Guide.choose(action,Number(id));break;
    case 'copy':Lineup.copy(id);break;
    case 'strategyDetail':LibrarySync.loadDiagram(id);break;
    case 'strategyNotes':LibrarySync.loadDiagram(id,true);break;
    case 'sync':LibrarySync.retry();break;
    case 'source':case 'heroSource':send(action,{id});break;
  }
});
document.addEventListener('change',e=>{
  if(e.target.dataset.trait){
    const t=e.target.dataset.trait;
    manual.traits[t]=+e.target.value;delete excluded.traits[t];
    render(true);
  }
});
Lineup.init();
Roster.init();
Notebook.init();
Studio.init();
Poster.init();
Settings.init();
LiveDesk.init();
function updateLibrary(){
  if(!db||tab!=='library'||Guide.active())return;
  // A local list filter never revisits the coach or changes a match target.
  paintTeams(boardNow(),null,true);
  $('#list').scrollTop=0;
}
$('#sort').onchange=$('#libraryFilter').onchange=$('#search').oninput=updateLibrary;
document.addEventListener('keydown',e=>{
  if(e.target.matches('input,select'))return;
  if(e.key==='Enter'&&e.target.matches('[data-do=detail]:not(button)'))LiveDesk.openLibrary(e.target.dataset.id);
});
let importing=false,pasteTab=null;
// The library owns guide images. Live board pastes stay local and cannot become imports.
function pasteBoard(){
  if(!native||!db||importing||dialog.open||Settings.visible())return;
  stopSettlement();
  TargetScan.cancel();importing=true;pasteTab=tab;
  native.core.invoke('dispatch',{msg:{type:'paste'}}).catch(error=>{importing=false;pasteTab=null;toast(String(error));});
}
document.addEventListener('paste',event=>{
  if(event.defaultPrevented||event.target.closest?.('input,textarea,select,[contenteditable],form,dialog')||
     !Array.from(event.clipboardData?.items||[]).some(item=>item.type.startsWith('image/')))return;
  if(tab!=='live'||document.querySelector(':popover-open'))return;
  event.preventDefault();pasteBoard();
});
// A menu may appear between the last board and the result screen. Keep the
// live session through that gap, but never through a pause or another source.
let settlementBoard=null,lastSettlementId=0;
function stopSettlement(){
  // Keep the previous round only as a floor for a still-open journal.
  // Switching back on an earlier round is not proof of the same match.
  if(settlementBoard)settlementBoard.at=null;
  Journal.stopSettlement();
}
function frame(data){
  const f=data.frame;
  const reliable=live&&data.source==='live'&&!data.held&&!f.roundHeld&&!importing&&!f.fromPaste&&!f.replay&&
    !f.seasonMismatch&&!mismatch&&!f.scout&&!f.draft&&!f.lineupPage&&!data.scanRequest&&
    !(f.finished&&(f.match||f.combat||f.round||f.choices?.length));
  if(!reliable)stopSettlement();
  else if(!f.finished)Journal.stopSettlement();
  if(live&&data.source==='live'){
    // Keep a replay separate from both the previous and next live session.
    if(f.replay)data={...data,source:'replay'};
    if((source==='replay')!==Boolean(f.replay)){
      if(Journal.active())Journal.finish();
      clearBoard();
    }
  }
  if(!live&&source==='clipboard'&&data.source!=='clipboard')clearBoard();
  if(f.seasonMismatch&&f.seasonMismatch!==db.set){
    if(mismatch!==f.seasonMismatch){
      Journal.discard();
      clearBoard();
      mismatch=f.seasonMismatch;
    }
    source=data.source;res=f.width+' × '+f.height;
    signal='疑似 S'+mismatch+' · 当前资料为 S'+db.set;
    render();return;
  }
  if(mismatch){
    mismatch=0;
    if(f.finished){signal='已结算';render();return;}
  }
  if(live&&data.source==='live'){
    if(f.finished){
      if(!reliable){TargetScan.cancel();return;}
      // The native reader issues increasing IDs for this process only. An
      // old result may arrive again after a new board has already started.
      const id=Number.isSafeInteger(f.settlementId)&&f.settlementId>0?f.settlementId:null;
      if(id&&id<lastSettlementId)return;
      if(id===lastSettlementId){
        if(Journal.latePlace(f.place,id)){
          signal='已结算 · 复盘名次已更新';setStatus();
        }
        return;
      }
      if(id)lastSettlementId=id;
      TargetScan.cancel();
      if(Journal.active()||Coach.hasSession()||Lineup.custom){
        // A rank on the first frame needs the same recent own-board evidence
        // as a delayed rank. A fresh own round can restore it after Alt+Tab.
        const age=settlementBoard?.at!=null?Date.now()-settlementBoard.at:Infinity;
        const linked=id&&age>=0&&age<=40000&&settlementBoard.set===db?.set&&settlementBoard.version===db?.version;
        Journal.finish(linked?f.place:null,linked?id:null);
        settlementBoard=null;
        clearBoard();source='live';signal='已结算 · 复盘已更新';render(true);
      }else stopSettlement();
      return;
    }
    if(f.scout){TargetScan.cancel();Coach.scouted(f,data.held);return;}
    if(f.draft){
      if(source!=='live'||!state?.board?.match||(!Journal.active()&&!Coach.hasSession()))return;
      Object.assign(f,{...state.board,round:f.round||auto.round,shop:[],choices:[],events:[],combat:false,draft:true,missions:[]});
    }
    if(f.match&&Coach.newGame(f)){Journal.finish();clearBoard();}
    if(reliable&&db&&f.match===true&&Number.isFinite(E.age(f.round,f.round))){
      const prior=Journal.active()&&settlementBoard;
      if(prior&&(prior.set!==db.set||prior.version!==db.version||!Number.isFinite(E.age(f.round,prior.round)))){
        prior.at=null;
      }else settlementBoard={at:Date.now(),round:f.round,set:db.set,version:db.version};
    }
  }
  if(native&&live&&data.source==='live'&&f.match&&!f.lineupPage&&TargetScan.pending&&data.scanRequest===TargetScan.request&&data.serial){
    send('targets',{serial:data.serial,title:'本局阵容',heading:'识别本局阵容',step:'打开收藏阵容，查看后期详情',targets:[]});
  }
  if(live&&data.source==='live'&&f.lineupPage){
    // A guide is not an observation of any owned units or of the shop.
    if(state)state.held=true;
    source='live';res=f.width+' × '+f.height;
    signal='阵容详情 · '+({checking:'正在核对弈子和站位…',read:'已识别阵容',covered:'返回棋盘后继续分析',incomplete:'名单不完整，保持详情页清晰可见'})[f.lineupPage];
    const picking=TargetScan.pending&&data.scanRequest===TargetScan.request;
    TargetScan.observe(f.lineupPage,data.target);
    if(native&&picking&&data.serial){
      const locked=!TargetScan.pending&&Lineup.custom;
      send('targets',{serial:data.serial,title:'本局阵容',heading:locked?'已锁定 · '+locked.name:'识别本局阵容',
        step:locked?'返回棋盘，继续跟阵':TargetScan.hint,targets:[]});
    }
    render();return;
  }
  Coach.advance(data);
  if(f.choices?.length)Coach.overlay(f,auto);
  if(data.source==='clipboard'){
    TargetScan.cancel();
    if(f.match&&!boardNow().lock)Guide.preview();
    state=null;live=false;lastBoard='';
  }
  source=data.source;res=f.width+' × '+f.height;
  state=E.stabilize(live&&source!=='replay'&&!f.lineupPage?state:null,f,Date.now());auto=state?.board||empty();
  signal=f.lineupPage?'截图中是阵容页，请使用对局棋盘':f.match?'':(data.source==='clipboard'?'截图中未找到棋盘，请用完整的 PC 版备战画面。':'备战时展开羁绊栏');
  // Follow an explicit paste only while still on the page it started on.
  if(data.source==='clipboard'&&tab!=='live'&&tab===pasteTab&&!$('#posterDialog').open)showTab('live');
  else render();
}
function receive(msg){
  const {type,data}=msg;
  if(Poster.receive(type,data))return;
  if(Studio.receive(type,data))return;
  if(Coach.receive(type,data))return;
  switch(type){
    case 'lineupSaved':if(live&&source==='live'&&!mismatch&&$('#autoArchive').checked)Roster.receive(data);break;
    case 'lineupRead':Lineup.receive(data);break;
    case 'appVersion':
      $('#appVersion').textContent='v'+data;
      AppUpdates.version();
      break;
    case 'appUpdate':AppUpdates.receive(data);break;
    case 'voiceCatalog':
      if(Sounds.catalog(data)){Settings.syncOverlay();LiveDesk.sync();}
      break;
    case 'rosterImport':Roster.prepare(RosterFile.templates(data));break;
    case 'library':
      TargetScan.cancel();
      if(db && (db.set!==data.set||db.version!==data.version)){
        Journal.finish();clearBoard(true);listOffsets.library=0;
      }
      if(dialog.open)closeModal(true);
      Lineup.refresh(data);
      db=data;
      LibrarySync.ready();
      Settings.vision({set:db.set,phase:'checking',detail:'正在核对内置模型…'});
      Journal.library(db);
      heroes=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
      traitMap=Object.fromEntries(db.traits.map(h=>[h.name,h]));
      items=Object.fromEntries(db.items.map(h=>[h.id,h]));
      Roster.load();
      Mains.read();
      Notebook.load();
      Studio.library();
      $('#version').textContent='S'+db.set+'  ·  '+db.version;
      $('#version').hidden=false;
      $('#source').textContent=num(db.battles)+' 局  ·  '+new Date(db.updated).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})+' 同步';
      render(true);Settings.refreshData();
      if(!started){
        started=true;
        if(native&&!live&&!source){
          send('autoStart');
        }
      }
      break;
    case 'strategyDetail':{
      if(!db||db.set!==data.set||db.version!==data.version||data.comp?.kind!=='guide')break;
      const team=db.comps.find(c=>c.compId===data.comp.compId&&c.kind==='guide');
      if(!team||!Array.isArray(data.comp.heroes)||team.heroes.length!==data.comp.heroes.length||
        team.heroes.some((h,i)=>h.heroId!==data.comp.heroes[i]?.heroId))break;
      const apply=data.guideOnly?SeasonBook.applyGuide:SeasonBook.applyDiagram;
      if(!apply(db,team,data.comp))break;
      guideChanges([team],!data.guideOnly);
      if(!$('#dataPane').hidden)Settings.refreshData();
      break;
    }
    case 'art':refreshArt(data);break;
    case 'coachDetailed':Settings.coachDetailed(data);break;
    case 'coachPosition':Settings.coachPosition(data);break;
    case 'diagnostics':
      $('#matchLog').checked=data===true;
      $('#matchLog').disabled=false;
      $('#matchLogHint').textContent=data?'已开启 · 实战时自动记录，最多 10 局':'只存本机，不含截图和密钥';
      break;
    case 'matchLogStatus':
      $('#matchLogHint').textContent=data;break;
    case 'visionStatus':Settings.vision(data);break;
    case 'progress':LibrarySync.progress(data);break;
    case 'libraryChecked':LibrarySync.checked(data);break;
    case 'libraryGuides':guideChanges(LibrarySync.guides(data));break;
    case 'syncIssue':LibrarySync.failed(data,true);break;
    case 'error':
      stopSettlement();
      if(live&&data==='等待金铲铲 PC 版启动'&&(mismatch||Coach.hasSession()||Journal.active())){
        Journal.finish();clearBoard();source='live';
      }
      if(live)state=E.stabilize(state,null,Date.now());else state=null;
      auto=state?.board||empty();res='';signal=data;
      render();break;
    case 'importDone':importing=false;pasteTab=null;if(data)toast(data);break;
    case 'suspended':
      stopSettlement();
      if(live){signal='切回游戏后继续识别';if(state)state.held=true;render();}
      break;
    case 'frame':frame(data);break;
    case 'live':{
      stopSettlement();
      const wasLive=live;
      if(!data)TargetScan.cancel();
      if(wasLive&&!data)Sounds.stopSalute();
      Motion.recognition(wasLive,!!data);
      live=!!data;mismatch=0;
      if(live){state=null;auto=empty();signal='';source='live';}
      else if((wasLive&&!source)||source==='live'||source==='replay'){source='paused';signal='';}
      render();break;
    }
    case 'copied':
      for(const el of $$('[data-do="copy"]')){
        if(el.dataset.id!==data)continue;
        if(el.dataset.glyph==='check')continue;
        const original=el.getAttribute('aria-label'),caption=el.dataset.caption;
        Actions.set(el,'check','已复制',caption==null?undefined:'已复制');
        setTimeout(()=>{if(el.isConnected&&el.dataset.glyph==='check')Actions.set(el,'copy',original,caption);},1400);
      }
      break;
    case 'toast':toast(data);break;
  }
}
LibrarySync.init();
setStatus();
if(native){
  native.event.listen('buddy-message',ev=>receive(ev.payload)).then(async()=>{
    await RosterFile.open(native.core.invoke,localStorage,message=>{
      if(db){Roster.load();Notebook.invalidate();render(true);}
      toast(message);
    });
    Roster.sync();send('ready');AppUpdates.read();AppUpdates.sync();Settings.syncOverlay();send('voiceCatalog');send('config');
    if(interval!==2)send('interval',{value:interval*1000});
  }).catch(e=>toast('连接失败 · '+String(e)));
}else{
  window.chrome.webview.addEventListener('message',ev=>receive(ev.data));
  Roster.sync();send('ready');send('voiceCatalog');AppUpdates.read();
}

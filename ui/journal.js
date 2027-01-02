'use strict';
// Only small summaries are persisted. Never store OCR strings, account/player names, pixels or API replies.
const Journal=(()=>{
  const key='buddyRounds2',patchKey='buddyPatch2',decision=DecisionReview.tracker();
  const read=(k,d)=>{try{return JSON.parse(localStorage.getItem(k))??d;}catch{return d;}};
  let warned=false;
  function write(k,v){
    try{localStorage.setItem(k,JSON.stringify(v));}catch{
      if(!warned){warned=true;toast('本地空间不足，本次复盘仅保留在内存');}
    }
  }
  let saved=read(key,[]),session=null,changes=[],focus=null,turn='',dirty=true,personal=new Map();
  // A result banner can precede the rank by several reads. This reference
  // lives only until the same native result ends, never across page loads.
  const placeWindow=12000;
  let pendingPlace=null;
  const validPlace=p=>Number.isInteger(p)&&p>=1&&p<=8;
  function stopSettlement(){pendingPlace=null;}
  if(!Array.isArray(saved))saved=[];
  saved=saved.filter(g=>Array.isArray(g?.turns)&&g.turns.length);
  function library(db){
    if(pendingPlace&&(pendingPlace.game.set!==db.set||pendingPlace.game.version!==db.version))stopSettlement();
    const snap={set:db.set,version:db.version,rows:db.comps.map(c=>[c.name,Math.round(c.top4Rate*10)/10])};
    const old=read(patchKey,null);
    if(old&&old.version===snap.version&&old.set===snap.set)changes=old.changes||[];
    else if(old?.rows&&old.set===snap.set){
      const prev=new Map(old.rows),cur=new Map(snap.rows);
      changes=snap.rows.map(([name,value])=>({name,delta:prev.has(name)?Number((value-prev.get(name)).toFixed(1)):null}))
        .filter(c=>c.delta==null||Math.abs(c.delta)>=1).sort((a,b)=>Math.abs(b.delta??99)-Math.abs(a.delta??99))
        .map(c=>c.name+(c.delta==null?' · 新收录':' · 前四率 '+(c.delta>0?'+':'')+c.delta+' 个百分点'))
        .concat([...prev.keys()].filter(n=>!cur.has(n)).map(n=>n+' · 本次未收录')).slice(0,6);
      if(!changes.length)changes=['阵容样本已更新'];
      toast('版本 '+db.version+' · '+changes[0]);
    }else if(old?.set!==undefined&&old.set!==snap.set){
      changes=['新赛季 S'+snap.set+' · 已切换阵容库'];toast(changes[0]);
    }
    write(patchKey,{...snap,changes});dirty=true;
    refresh(db.set);
  }
  function refresh(set){
    Notebook.invalidate();
    personal=new Map();
    for(const game of saved){
      const row=game.turns.at(-1);
      if(game.set!==set||!row?.locked||row.id==='imported')continue;
      const v=personal.get(row.id)||{name:row.team,games:0,places:[],often:{}};
      v.games++;if(validPlace(game.place))v.places.push(game.place);
      for(const tip of new Set(game.turns.flatMap(t=>t.tips)))v.often[tip]=(v.often[tip]||0)+1;
      personal.set(row.id,v);
    }
  }
  function preference(id){
    const v=personal.get(id);
    if(!v||v.games<2)return '';
    const repeated=Object.entries(v.often).find(([,n])=>n>=2)?.[0];
    return repeated?'之前多次出现「'+repeated+'」，本局提前检查':'本赛季使用过 '+v.games+' 次';
  }
  function memories(since){
    const groups=new Map();
    for(const game of saved){
      if(game.set!==db.set||game.date<=since)continue;
      const last=game.turns.at(-1);
      if(!last||(!last.locked&&!last.commit))continue;
      const id=last.localId||last.id;
      if(id==='imported')continue;
      const c=Lineup.find(id);
      if(!c||(!last.roster&&game.version!==db.version)||last.roster&&last.roster!==Mains.stamp(c))continue;
      const v=groups.get(id)||{id,name:c.name,games:0,places:[],often:{}};
      v.games++;
      if(validPlace(game.place))v.places.push(game.place);
      for(const tip of new Set(game.turns.filter(t=>(t.localId||t.id)===id).flatMap(t=>t.tips)))v.often[tip]=(v.often[tip]||0)+1;
      groups.set(id,v);
    }
    return [...groups.values()].sort((a,b)=>b.games-a.games);
  }
  function track(plan,frame){
    if(!$('#recordGames').checked)return;
    const {b,r}=plan;
    decision.observe(plan,db,JSON.stringify([db.set,db.version,b.goal,b.lock,r.c.compId,Mains.stamp(r.c)]),frame);
  }
  function shown(message){
    if(!session||!$('#recordGames').checked||!decision.shown(message,Date.now()))return;
    dirty=true;
    if(tab==='review')paint();
  }
  function observe(plan){
    const {b,r,play,route}=plan;
    if(!$('#recordGames').checked||!b.round||!/^([1-9])-[1-7]$/.test(b.round)||b.combat||b.draft||b.rolling)return;
    if(!session){
      stopSettlement();
      session={date:Date.now(),version:db.version,set:db.set,turns:[]};
    }
    const arr=session.turns,last=arr.at(-1),same=last?.round===b.round;
    const before=same?arr.at(-2):last;
    if(before&&!Number.isFinite(E.age(b.round,before.round)))return;
    const {hp,gold,level}=b.economy;
    const events=E.unique([...(same?last.events:[]),...b.events.filter(e=>e.kind!=='move').map(e=>(
      {buy:'买入',upgrade:'升星',sell:'疑似卖出'}[e.kind]||'变化')+' '+short(heroes[e.id]?.name||''))]).slice(-6);
    const tips=[];
    if(before&&E.age(b.round,before.round)===1){
      if(before.level===level&&level<route.target&&gold!=null&&before.gold>=gold+16&&hp>45)tips.push('升人口前花费较多');
      if(play.gear.assigned.some(g=>g.type==='craft'&&before.craft?.includes(g.equipId)))tips.push('可合装备跨回合闲置');
      if(before.level===level&&level<route.target&&route.cost&&gold>=50+route.cost)tips.push('有余钱升级');
    }
    if(E.damage(b.round,hp,before)>=12)tips.push('单轮掉血较多');
    const row={round:b.round,level,hp,gold,id:r.c.compId,team:r.c.name,locked:!!b.lock,
      localId:r.c.archive?.sourceId||r.c.archive?.id,roster:Mains.stamp(r.c),
      commit:r.matched.length>=Math.max(3,Math.ceil(E.playable(r.c).length*.6)),
      move:play.immediate,events,tips,craft:play.gear.assigned.filter(g=>g.type==='craft').map(g=>g.equipId),
      names:b.units.slice(0,18).map(id=>short(heroes[id]?.name||'')),augments:b.augments.map(id=>db.hex[id]).filter(Boolean)};
    if(same){
      for(const k of ['level','hp','gold'])row[k]??=last[k];
      if(!row.names.length)row.names=last.names;
      if(JSON.stringify(row)===JSON.stringify(last))return;
      arr.pop();
    }
    arr.push(row);if(arr.length>64)arr.shift();dirty=true;
  }
  function persist(){
    write(key,saved);refresh(db.set);dirty=true;
  }
  function finish(place,settlementId){
    if(!session||!$('#recordGames').checked){discard();return;}
    const opportunity=decision.snapshot();
    if(opportunity&&session.turns.some(t=>t.round===opportunity.round))session.decision=opportunity;
    const valid=validPlace(place),game={...session,place:valid?place:null};
    const keep=valid||game.turns.length>=2;
    if(keep){
      saved=[game,...saved].slice(0,40);
      if(focus===session)focus=game;
      persist();
    }
    discard();
    if(place==null&&Number.isSafeInteger(settlementId)&&settlementId>0&&
       game.set===db.set&&game.version===db.version&&game.turns.length){
      // Even a one-turn session would qualify if a rank were visible now.
      // Keep it in memory until that happens. Never borrow a previous entry.
      pendingPlace={game,keep,settlementId,at:Date.now()};
    }
  }
  function replace(game,next){
    const index=saved.indexOf(game);
    if(index<0)return false;
    saved[index]=next;
    if(focus===game)focus=next;
    if(pendingPlace?.game===game)stopSettlement();
    persist();paint();
    return true;
  }
  function latePlace(place,settlementId){
    const item=pendingPlace;
    if(!item)return false;
    const {game,keep,at}=item,elapsed=Date.now()-at;
    if(session||!$('#recordGames').checked||game.set!==db.set||game.version!==db.version||
       settlementId!==item.settlementId||elapsed<0||elapsed>placeWindow||
       game.place!=null||game.placeSource==='manual'){
      stopSettlement();return false;
    }
    if(elapsed===0||!validPlace(place))return false;
    stopSettlement();
    const next={...game,place};
    if(keep)return replace(game,next);
    saved=[next,...saved].slice(0,40);
    persist();paint();
    return true;
  }
  function selected(){
    if(focus&&saved.includes(focus))return focus;
    return session?null:saved[0]||null;
  }
  function setPlace(game,place){
    if(!game||game!==selected()||place!==null&&!validPlace(place))return false;
    return replace(game,{...game,place,placeSource:'manual'});
  }
  const feedbackKinds=[
    ['sight','scanTeam','没看清','棋盘或商店没看清'],
    ['budget','coins','没算到','没算到费用或条件'],
    ['choice','route','选错了','建议的方案不合适'],
    ['late','timer','提醒晚了','提醒出现得太晚']
  ];
  function feedback(game,kind){
    if(!game||game!==selected()||!feedbackKinds.some(([id])=>id===kind)||
       !DecisionReview.describe(game.decision)||!game.turns.some(t=>t.round===game.decision.round))return false;
    // An annotation does not change the game, invalidate a pending result
    // or train a preference. Store only a fixed category on this local record.
    if(game.feedback===kind)delete game.feedback;
    else game.feedback=kind;
    write(key,saved);
    return true;
  }
  function feedbackView(game){
    if(game===session)return '';
    const options=feedbackKinds.map(([id,glyph,caption,hint])=>Actions.button(
      'class="outline" type="button" data-issue="'+id+'" aria-pressed="'+(game.feedback===id)+'"',
      glyph,hint+'，再次点击取消',null,caption)).join('');
    return '<div class="reviewFeedback" role="group" aria-label="给这次建议做个本机标记">'+
      '<small>标记问题 · 仅本机</small><div>'+options+'</div></div>';
  }
  function compareView(opportunity){
    const pair=DecisionReview.comparison(opportunity);
    if(!pair)return '';
    const plan=(label,p)=>'<div><dt>'+label+'</dt><dd><strong>'+esc(p.title)+'</strong>'+
      '<p>'+esc(p.detail)+'</p></dd></div>';
    return '<details class="reviewCompare"><summary>同一回合，保前四还是冲第一？</summary>'+
      '<dl>'+plan('保前四',pair.safe)+plan('冲第一',pair.win)+'</dl><p>'+esc(pair.condition)+'</p></details>';
  }
  function discard(){stopSettlement();decision.clear();session=null;dirty=true;}
  function clear(){
    Notebook.invalidate();
    discard();saved=[];personal.clear();write(key,[]);focus=null;turn='';dirty=true;
  }
  const pct=v=>v.places.length?Math.round(v.places.filter(n=>n<=4).length/v.places.length*100)+'% 前四 · '+v.places.length+' 局有名次':'暂无名次';
  function paint(force=false){
    if(tab!=='review'||(!force&&!dirty))return;
    dirty=false;
    const pane=$('#review'),all=session?[session,...saved]:saved;
    // Two records may have the same timestamp. Follow the exact object and
    // its selected round through a new session, a late rank or an edit.
    const picked=all.includes(focus)?focus:null;
    if(!picked){focus=null;turn='';}
    const game=picked||all[0],rounds=game?.turns.slice().reverse()||[],point=rounds.find(r=>r.round===turn)||rounds[0];
    const stats=[...personal.values()].sort((a,b)=>b.games-a.games).slice(0,5);
    const header='<div class="reviewHead"><div><h1>对局复盘</h1><small>本机记录 · '+saved.length+' / 40</small></div>'+
      (game?action('clearReview','trash','清除复盘和本机偏好','','outline',null,'清空复盘'):'')+'</div>';
    const versions=changes.length?'<div class="versionMoves"><b>'+esc(db.version)+' 版本变化</b>'+changes.map(t=>'<span>'+esc(t)+'</span>').join('')+'</div>':'';
    const statsView=stats.length?'<section class="recordStats" aria-label="常用阵容战绩">'+stats.map(s=>'<div><b>'+esc(s.name)+' <span>× '+s.games+'</span></b><small>'+pct(s)+'</small></div>').join('')+'</section>':'';
    if(!game){
      pane.innerHTML=header+versions+'<div class="blank reviewEmpty">'+icon('chart')+'<h2>暂无对局</h2>'+($('#recordGames').checked?'实时读盘后自动记录每轮局势':'已关闭本机复盘')+'</div>';return;
    }
    const recent=all.map((g,i)=>'<option value="'+i+'" '+(g===game?'selected':'')+'>'+esc((g===session?'进行中 · ':new Date(g.date).toLocaleString('zh-CN')+' · ')+g.turns.at(-1).team+' · '+(validPlace(g.place)?'第 '+g.place+' 名':'名次未知'))+'</option>').join('');
    const notes=E.unique(rounds.flatMap(r=>r.tips)).filter(tip=>!point.tips.includes(tip)).slice(0,4);
    const economy=r=>esc(r.level??'–')+' 级 · '+esc(r.gold??'–')+' 金 · '+esc(r.hp??'–')+' 血';
    const list=rounds.map((r,n)=>'<div class="reviewRow '+(r===point?'current':'')+'"><b>'+esc(r.round)+'</b><span>'+esc(r.team)+'</span><small>'+economy(r)+'</small>'+
      action('reviewTurn',r===point?'check':'route',(r===point?'当前':'查看')+' '+r.round+' 回合',String(n),'text',null,r===point?'当前':'查看')+'</div>').join('');
    const line=(label,text)=>text?'<div><dt>'+label+'</dt><dd>'+esc(text)+'</dd></div>':'';
    const index=rounds.indexOf(point);
    const step=(n,dir,caption)=>Actions.button('class="outline" data-do="reviewTurn" data-step="'+dir+'" data-id="'+n+'"'+
      (rounds[n]?'':' disabled'),'arrow',caption+(rounds[n]?' · '+rounds[n].round+' 回合':''),null,caption);
    const place=game===session?'<span>进行中</span>':validPlace(game.place)?'<span'+(game.place<=4?' class="placed"':'')+'>'+
      icon(game.place<=4?'medal':'flag')+'第 '+esc(game.place)+' 名</span>':'';
    const edit=typeof ReviewRank==='undefined'?'':ReviewRank.button(game===session?null:game);
    const metrics=[['level',point.level,'级'],['coins',point.gold,'金'],['heart',point.hp,'血']].map(([glyph,value,unit])=>
      '<span>'+icon(glyph)+esc(value??'–')+' '+unit+'</span>').join(' ');
    const opportunity=game===session?decision.snapshot():game.decision;
    const card=DecisionReview.describe(opportunity);
    const jump=card?rounds.findIndex(r=>r.round===opportunity.round):-1;
    const highlight=jump<0?'':'<aside class="reviewDecision"><div><b>关键决策 · '+esc(card.title)+'</b>'+
      (jump===index?'':action('reviewTurn','route','查看关键回合',String(jump),'text',null,'回看这轮'))+
      '</div><p>'+esc(card.offer)+'</p><small>'+esc(card.display)+'</small><p>'+esc(card.result)+'</p>'+
      compareView(opportunity)+feedbackView(game)+'</aside>';
    const detail='<section class="reviewFocus" aria-labelledby="reviewTurnTitle">'+
      '<div class="reviewTurnHead"><div><small>S'+esc(game.set)+' · '+esc(game.version)+' '+place+edit+'</small>'+
      '<h2 id="reviewTurnTitle"><span>'+esc(point.round)+'</span> '+esc(point.team)+'</h2></div>'+
      (rounds.length>1?'<div class="reviewSteps">'+step(index+1,'prev','上一条')+step(index-1,'next','下一条')+'</div>':'')+'</div>'+
      '<p class="reviewEconomy">'+metrics+'</p>'+
      '<dl>'+line('当时建议',point.move)+line('持有弈子',point.names.join(' · ')||'未确认持有')+
      line('已选强化',point.augments.join(' · '))+line('本轮变化',point.events.join(' · '))+
      line('本轮复查',point.tips.join(' · '))+'</dl></section>';
    const at=pane.scrollTop,statsLeft=$('.recordStats')?.scrollLeft;
    const compareOpen=!force&&pane.querySelector?.('.reviewCompare')?.open;
    // A live read replaces the list. Keep a keyboard user on the same round,
    // even when a new entry has shifted all the numeric button indices.
    const active=!force&&pane.contains(document.activeElement)?document.activeElement:null;
    const focusedRound=active?.closest('.reviewRow')?.querySelector('b').textContent;
    pane.innerHTML=header+versions+'<div class="reviewPicker">'+statsView+'<select id="reviewSelect" aria-label="本机对局">'+Actions.selectLabel+recent+'</select></div>'+
      '<div class="reviewLayout"><section class="reviewTurns"><h3>回合记录 <small>'+rounds.length+' 回合</small></h3>'+list+'</section>'+
      '<div class="reviewDetail">'+highlight+detail+(notes.length?'<p class="reviewNotes"><b>其他回合</b>'+esc(notes.join(' · '))+'</p>':'')+'</div></div>';
    const compare=pane.querySelector?.('.reviewCompare'),labels=pane.querySelector?.('.reviewFeedback');
    if(compare&&compareOpen)compare.open=true;
    if(labels)labels.onclick=e=>{
      const control=e.target.closest('button[data-issue]');
      if(!control||!labels.isConnected||!feedback(game,control.dataset.issue))return;
      for(const b of labels.querySelectorAll('button'))b.setAttribute('aria-pressed',String(b.dataset.issue===game.feedback));
    };
    $('.reviewRow.current button').setAttribute('aria-current','true');
    $('#reviewSelect').onchange=e=>{focus=all[+e.target.value];turn='';paint(true);$('#reviewSelect').focus({preventScroll:true});};
    pane.scrollTop=at;
    if(statsLeft&&stats.length)$('.recordStats').scrollLeft=statsLeft;
    if(active){
      const target=focusedRound?$$('.reviewRow button')[rounds.findIndex(r=>r.round===focusedRound)]:
        active.dataset.step?$('.reviewSteps [data-step="'+active.dataset.step+'"]:enabled'):
        active.dataset.issue?Array.from(labels?.querySelectorAll('button')||[]).find(b=>b.dataset.issue===active.dataset.issue):
        active.id==='reviewSelect'?$('#reviewSelect'):null;
      target?.focus({preventScroll:true});
    }
  }
  function select(n,step){
    const game=selected()||session;
    const row=game?.turns.at(-1-n);
    if(!row)return;
    focus=game;turn=row.round;paint(true);
    const current=$('.reviewRow.current button'),next=step&&$('.reviewSteps [data-step="'+step+'"]:enabled');
    (next||step&&$('.reviewSteps button:enabled')||current).focus({preventScroll:true});
    // Stacked layouts put the details above the list. On wide windows the
    // sticky details are already visible next to the selected turn.
    const panel=$('.reviewDetail');
    if(getComputedStyle(panel).position!=='sticky')panel.scrollIntoView({block:'nearest'});
    else if(step)current.scrollIntoView({block:'nearest'});
    Motion.enter(panel,0,step==='prev'?-6:6);
  }
  return {track,shown,token:decision.token,interrupt:decision.interrupt,observe,finish,latePlace,stopSettlement,
    selected,setPlace,feedback,discard,library,paint,preference,memories,clear,select,active:()=>!!session};
})();

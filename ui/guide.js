'use strict';
const Guide=(()=>{
  let shopKey='',selected='', stepIndex=0, buildIndex=0;
  let entered=false,following=false,suggested=false, returnTop=0, lastView='', lastData=null, manualStage=false;
  let pickerReturn=null,liveView=null,libraryView=null;
  const current=()=>Lineup.find(selected);
  const keyOf=el=>el.dataset.play||el.dataset.rule||el.querySelector('summary')?.textContent;
  const expandedSections=()=>new Set($$('#guide details[open]').map(keyOf));
  const shownPhase=()=>$('#rosterStages [data-phase]:not([hidden])')?.dataset.phase;
  function grid(lineup){
    const columns=Array.from({length:4},()=>Array(7).fill(null));
    for(const h of lineup){
      const [y,x]=String(h.position||'').split(',').map(Number);
      if(y>=1&&y<=4&&x>=1&&x<=7)columns[y-1][x-1]=h;
    }
    return '<div class="battle">'+columns.map(row=>'<div class="brow">'+row.map(h=>{
      if(!h)return '<div class="hex"></div>';
      const id=h.heroId||h.heroBaseId, name=heroes[id]?.name||h.heroName;
      if(h.archived&&!id)return '<div class="hex" title="额外占位，不参与搜牌"><span class="extraHex">占位</span></div>';
      const pic=heroes[id]?heroButton(id,image('h',id)):'';
      const rank=h.archived&&[2,3,4].includes(h.heroStarNum)?'<span class="rosterRank">'+'★'.repeat(h.heroStarNum)+'</span>':'';
      return '<div class="hex" style="background:'+accent[heroes[id]?.price||0]+'">'+pic+rank+'<small>'+esc(short(name||''))+'</small></div>';
    }).join('')+'</div>').join('')+'</div>';
  }

  function guideBoard(c){
    if(c.heroes.length&&c.heroes.every(h=>h.position))return grid(c.heroes);
    if(c.kind==='guide')return action('strategyDetail','refresh','从 DataTFT 加载攻略站位',c.compId,'outline',null,'加载攻略站位')+
      '<small id="diagramStatus" class="smallnote" role="status"></small>';
    return '<p class="smallnote">这组对局只统计了阵容，未提供站位。</p>';
  }
  function guideCommentary(c,notes){
    const status=SeasonBook.coverage(db,c);
    if(!status)return '';
    const content=section('运营攻略','DataTFT')+notes;
    if(!status.missing.length)return content;
    if(status.conflict)return content+'<p class="smallnote">榜单和原攻略的名单有出入，暂不引用这套攻略。</p>';
    const diagram=c.heroes.every(h=>h.position);
    if(!diagram)return notes?content:content+'<p class="smallnote">加载攻略站位时，会一并核对运营文字。</p>';
    const label=status.present?'缺少'+status.missing.join('、'):'暂未同步到攻略正文';
    return content+'<div class="guideRetry"><span class="smallnote">'+label+'</span>'+
      action('strategyNotes','refresh','仅补载这套阵容的 DataTFT 攻略',c.compId,'outline',null,'补载攻略')+
      '<small id="diagramStatus" class="smallnote" role="status"></small></div>';
  }
  function guidePhase(c,b,waiting,notes){
    const team=Coach.current()?.r;
    return !waiting&&Coach.inGame()&&Coach.matchReady()&&!auto.roundHeld&&
      team?.c.compId===c.compId&&team.required?.length===0?SeasonBook.guidePhase(b.round,notes):'';
  }
  function liveNotes(commentary,phase){
    const text=phase&&commentary?.[phase];
    return text?SeasonBook.guideHTML({[phase]:text},esc,phase):'';
  }
  function guideOrigin(notes,phase,b){
    return SeasonBook.mentionsRound(notes?.[phase],b.round)?'DataTFT · '+b.round:'DataTFT';
  }
  function guideGuard(b){
    const {protect,name,checking}=b.funds||{};
    if(checking)return '还在核对投资强化，先别照攻略花钱。';
    if(protect>0)return (name||'投资保护')+' 生效，先留 '+protect+' 金，攻略里的花费按本局余额调整。';
    return '';
  }
  function liveReference(notes,origin,guard){
    return notes?'<details class="gameGroup guidePlay gameRoute" data-play="guide"><summary>本阶段攻略 <span class="origin">'+esc(origin)+'</span></summary>'+
      (guard?'<p class="guideGuard">'+esc(guard)+'</p>':'')+notes+'</details>':'';
  }
  function guidesChanged(teams,diagram=false){
    if(!selected||tab==='review')return;
    const team=current();
    if(!team||!teams.includes(team))return;
    const b=boardNow();
    if(diagram){
      lastData=null;
      paint(team,b);
      return;
    }
    // Leave the board, population controls, open sections and the focused
    // button in place. A live guide only displays the current phase.
    const wrap=$('#guideScroll'),top=wrap.scrollTop,notes=SeasonBook.guide(db,team);
    const phase=guidePhase(team,b,E.missingConditions(db,team,b).length>0,notes);
    if(tab==='live'){
      const copy=liveNotes(notes,phase),origin=guideOrigin(notes,phase,b),old=wrap.querySelector('[data-play="guide"]');
      if(!copy)old?.remove();
      else if(old){
        const body=old.querySelector('.guideNotes');
        old.querySelector('.origin').textContent=origin;
        if(body.querySelector('[aria-current]')?.dataset.guidePart!==phase||body.querySelector('dd')?.textContent!==notes[phase].trim())body.outerHTML=copy;
      }else{
        const next=wrap.querySelector('[data-play="route"]');
        if(next)next.insertAdjacentHTML('beforebegin',liveReference(copy,origin,guideGuard(b)));
        else wrap.insertAdjacentHTML('beforeend',liveReference(copy,origin,guideGuard(b)));
      }
      if(Coach.current()?.r.c===team&&Coach.inGame())Match.paint(Coach.current());
    }else{
      const part=wrap.querySelector('[data-guide-notes]');
      if(!part)return;
      part.innerHTML=guideCommentary(team,SeasonBook.guideHTML(notes,esc,phase));
      LibrarySync.diagram();
    }
    wrap.scrollTop=top;
  }
  function planHint(c,b,playing,opening=E.openingPlan(db,c,heroes)){
    const active=playing?Coach.current():null;
    const profile=active?.route.plan||E.profile(c);
    const {team,lead,front,support,stages}=profile;
    if(!lead)return '';
    const portrait=(id,role)=>heroes[id]?heroButton(id,image('h',id),'heroHit',role+' · '+heroes[id].name):'';
    const line=(title,content)=>content?'<div><b>'+title+'</b><div>'+content+'</div></div>':'';
    const roles=[[lead,'主力'],[front,'前排'],[support,'副核']].filter(([h])=>h&&heroes[h.heroId]).map(([h,role])=>{
      const gear=(c.equips||[]).filter(e=>e.heroId===h.heroId&&items[e.equipId]).slice(0,2);
      return '<span class="rolePair">'+portrait(h.heroId,role)+'<small>'+role+'</small>'+gear.map(e=>'<img class="routeItem" src="'+baseImage+db.set+'-i'+esc(e.equipId)+'.png?v='+artRev+'" alt="'+esc(items[e.equipId].name)+'" title="'+esc(items[e.equipId].name)+'">').join('')+'</span>';
    }).join('');
    const first=stages.find(x=>x.n<=6&&x.build.heroes.every(h=>heroes[h.heroBaseId]));
    const diagram=first?null:opening;
    const starter=first?.build.heroes.map(h=>h.heroBaseId)||diagram?.ids||[];
    const retained=diagram?.retained||starter.filter(id=>team.some(h=>h.heroId===id));
    const start=retained.length?retained:starter;
    const initial=diagram?(retained.length?retained.map(id=>portrait(id,'前期与成型共用')).join('')+'成型也用':
      '全部用于过渡'):start.map(id=>portrait(id,retained.length?'过渡可留':'过渡样本')).join('');
    const focus=active?.route.focus,gate=b.tasks[lead.heroId];
    const chase=team.filter(h=>E.core(h)&&h.price<=3&&h.heroStarNum===3);
    const primary=focus?team.find(h=>h.heroId===focus):!active?chase.find(h=>h.isCarry)||chase[0]:null;
    const level=active?.route.target||(primary?primary.price+4:lead.price>=5?9:8);
    const roll=active?.play.tempo.roll;
    const seek=roll?.id||active?.play.adapt?.seek||primary?.heroId||lead.heroId;
    const pace=gate&&!gate.ready&&!active&&!gate.blocked&&!taskEvidence(b,[gate])?
      (gate.min?esc(gate.min)+' 级起，':'')+'解锁后再找 '+portrait(lead.heroId,'解锁目标'):
      gate&&!gate.ready?portrait(lead.heroId,'解锁目标')+esc(gate.conflict?gate.note:gate.blocked?'形态互斥，先保过渡':gate.next||'等解锁确认'):
      roll?.stopped?'本轮停 D':roll?.max?'D '+portrait(seek,'刷新目标')+' × '+roll.max+' · '+roll.keep+' 金停':
      active?.play.tempo.purchase?'本店优先，买后复核':
      roll?.threshold?'攒到 '+roll.threshold+' 金找 '+portrait(seek,'刷新目标'):
      active?.play.tempo.upgrade&&roll?.level?'升 '+active.play.tempo.upgrade.level+'，'+roll.level+' 级找 '+portrait(seek,'升级后补强'):
      (primary?level+' 级追 '+portrait(primary.heroId,'追三星')+' 三星':
        level+' 级补 '+portrait(seek,'补强目标')+' 两星');
    const reserve=team.filter(h=>!starter.includes(h.heroId)&&!b.units.includes(h.heroId)&&
      (E.core(h)||h===front||h===support)&&!b.tasks[h.heroId]?.blocked).slice(0,3);
    const late=reserve.map(h=>portrait(h.heroId,'成型补位')).join('');
    const detail=active?.play.adjustment||'';
    const premise=first?'开局参考 '+first.n+' 人口过渡样本（'+num(first.build.sampleCount)+' 局）。':
      diagram?'对照 DataTFT 的 '+starter.length+' 人口示意图和成型名单，找出两边共用的弈子。':
      team.some(h=>h.position)?'按本套弈子、费用和站位推算。':'按本套弈子和费用推算。';
    return '<div class="strategy compRoute">'+line('分工',roles)+
      line(diagram?starter.length+' 人口':retained.length?'开局留':'过渡',initial)+line('节奏',pace)+line('成型补',late)+
      (detail?line('本轮',esc(detail)):'')+'</div>'+
      '<details class="reason"><summary>推算依据</summary><p>'+premise+
      (lead.isCarry?'':'主力未标注，按名单顺序和核心标记推算。')+
      (active?'按当前持牌、近期掉血、装备和同行调整，商店来牌单独核对。':'本局选用后会结合实战读数调整。')+'</p></details>';
  }
  function route(chooseBest=true){
    const c=Lineup.find(selected);
    const b=boardNow();
    const s=c?.steps?.[stepIndex]; if(!s?.builds?.length||!$('#stage'))return;
    const choices=s.builds;
    if(chooseBest){
      const overlap=p=>p.heroes.filter(h=>b.units.includes(h.heroBaseId)).length;
      buildIndex=choices.reduce((best,p,i)=>overlap(p)>overlap(choices[best])?i:best,0);
    }
    if(!choices[buildIndex])buildIndex=0;
    const p=choices[buildIndex],eligible=!E.missingConditions(db,c,b).length;
    const current=E.unique(p.heroes.map(h=>h.heroBaseId)).filter(id=>heroes[id]);
    const previous=c.steps[stepIndex-1]?.builds[0]?.heroes.map(h=>h.heroBaseId)||[];
    const next=c.steps[stepIndex+1]?.builds[0]?.heroes.map(h=>h.heroBaseId)||E.playable(c).map(h=>h.heroId);
    const out=current.filter(id=>!next.includes(id)), enter=next.filter(id=>!current.includes(id));
    const need=current.filter(id=>!b.units.includes(id)).sort((a,d)=>Number(b.shop.includes(d))-Number(b.shop.includes(a)));
    const line=a=>esc(E.unique(a).filter(id=>heroes[id]).map(id=>short(heroes[id].name)).join('、')||'无');
    const info=(p.avgPlacement!=null?'均排 '+p.avgPlacement.toFixed(2):p.winRate!=null?'阶段胜率 '+p.winRate.toFixed(1)+'%':'')+' · '+num(p.sampleCount)+' 局'+(p.sampleCount<50?'（小样本）':'');
    $('#stage').innerHTML='<div class="quick">'+c.steps.map((lv,i)=>action('stage','people',lv.peopleNum+' 人口',i,'filter '+(i===stepIndex?'active':''),lv.peopleNum)).join('')+'</div>'+
      '<div class="routeBox"><div class="quick">'+choices.map((_,i)=>action('plan','layers','方案 '+(i+1),i,'filter '+(i===buildIndex?'active':''),i+1)).join('')+'<span class="spacer"></span><span class="smallnote">'+info+'</span></div>'+
      '<div class="lineup">'+current.map(id=>face(heroes[id],b.units.includes(id),eligible&&b.shop.includes(id))).join('')+'</div>'+
      (b.units.length?'<p>当前还缺　<span id="needAtStage">'+line(need)+'</span></p>':previous.length?'<p>本档补入　'+line(current.filter(id=>!previous.includes(id)))+'</p>':'')+
      '<p><span class="routeLabel">阵容对比</span>转到'+(c.steps[stepIndex+1]?c.steps[stepIndex+1].peopleNum+' 人口':'目标阵容')+'　'+(enter.length?'补 '+line(enter):'保持现有弈子')+(out.length?'　可换下 '+line(out):'')+'</p>'+
      '<details><summary>过渡站位</summary>'+grid(p.heroes)+'</details></div>';
  }

  function section(label,source='',inferred=false){
    const note=source?'<span class="origin '+(inferred?'inferred':'')+'">'+source+'</span>':'';
    return '<h3 class="subTitle">'+label+note+'</h3>';
  }
  function equipment(c,units,source){
    const rows=units.map(h=>{
      const gear=c.equips.filter(e=>e.heroId===h.heroId).map(e=>items[e.equipId]).filter(Boolean);
      if(!gear.length)return '';
      return '<div class="equipline" data-do="hero" data-id="'+h.heroId+'">'+
        heroButton(h.heroId,image('h',h.heroId))+'<strong>'+esc(short(h.heroName))+'</strong>'+
        gear.map(item=>'<span title="'+esc(item.name)+'">'+image('i',item.id,'item')+'</span>').join('')+'</div>';
    }).join('');
    return rows?section('核心出装',source||(c.archive?'游戏画面识别':'DataTFT'))+'<div class="equipment">'+rows+'</div>':'';
  }
  function taskAdvice(t,plan){
    if(!t||t.blocked)return '';
    const s=plan?.synergy;
    const projection=s?.goal===t.id?s:s?.others?.find(p=>p.goal===t.id);
    if(projection?.hint)return '本局试算 · '+projection.hint;
    const action=t.fromPanel?t.note:t.next;
    return action&&!action.startsWith('场上已识别')?action:'';
  }
  // Shop and bench changes need not rebuild the guide or move its scroll position.
  function updateAdvice(plan){
    for(const row of $$('#guide .taskRow[data-task]')){
      const el=row.querySelector('.taskNext'),label=el.querySelector('span');
      const text=taskAdvice(plan.b.tasks[row.dataset.task],plan);
      if(label.textContent!==text)label.textContent=text;
      el.hidden=!text;
    }
  }
  function taskRow(t,b,portrait=true,active){
    const h=heroes[t.id];
    const canToggle=t.marked||!!(hasBoard(b)||b.shop.length||b.round)&&!t.ready&&!t.blocked;
    const auto=!t.marked&&t.reading?.done&&(t.label==='已解锁'||t.conflict);
    const toggle=auto?Actions.button('class="missionToggle" data-coach="dismissTask" data-id="'+t.id+'"','reset','读错了，本局忽略'+h.name+'的自动记录'):canToggle&&(t.marked||!t.fromPanel||t.reading.stale)?Actions.button('class="missionToggle" data-coach="mission" data-id="'+t.id+'" aria-pressed="'+t.marked+'"',
      t.marked?'check':'unlock',(t.marked?'撤销本局解锁标记 · ':'本局已解锁 · ')+h.name):'';
    const token=(n,max,label)=>'<span class="taskMeter"><progress value="'+Math.min(n,max)+'" max="'+max+'" aria-label="'+esc(label)+'"></progress>'+esc(label)+'</span>';
    const meters=t.ready||t.blocked?'':(t.min&&t.level?token(t.level,t.min,t.level+'/'+t.min+' 级'):'')+
      (t.progress?token(t.value,t.target,t.progress):'');
    const status=t.label===t.progress?(t.fromPanel?'任务栏':'棋盘估算'):t.label;
    const origin=t.fromPanel&&!t.reading.stale&&status!=='任务栏'?'任务栏':auto?(t.reading.source==='seen'?'来牌记录':'任务栏'):'';
    const action=taskAdvice(t,active);
    const detail=t.blocked?t.note:Season.describe(h);
    const source=h.corrected?Actions.button('class="text" data-coach="ref" data-id="https://shouyou.3dmgame.com/gl/645250.html"','link','查看星级补充依据 · 3DM 手游'):'';
    return '<div class="taskRow '+(t.ready?'isDone':t.blocked?'isBlocked':'')+'" data-task="'+t.id+'">'+
      (portrait?heroButton(t.id,image('h',t.id)):'')+'<div class="taskText"><div><b>'+esc(short(h.name))+'</b><small>'+esc(status)+'</small>'+(origin?'<span class="taskSource">'+icon('scan')+origin+'</span>':'')+source+'</div>'+
      '<p>'+esc(detail)+'</p>'+(meters?'<div class="taskMeters">'+meters+'</div>':'')+
      '<p class="taskNext"'+(action?'':' hidden')+'>'+icon('arrow')+'<span>'+esc(action)+'</span></p></div>'+toggle+'</div>';
  }
  function taskEvidence(b,rows){
    return b.round||b.units.length||b.shop.some(Boolean)||rows.some(t=>t.ready||t.reading||t.marked);
  }
  function missions(c,b,active){
    const rows=Season.forComp(c,b),first=rows.find(t=>t.id===active?.task?.id)||Season.priority(c,b);
    const other=rows.filter(t=>t!==first);
    const tour=b.tours.map(t=>'<div class="prismatic">'+icon('spark')+'<div><b>'+esc(t.name)+'</b><p>'+esc(t.goal)+'</p></div></div>').join('');
    if(!first)return tour;
    const rest=other.length?'<details class="taskRest"><summary>其余任务 · '+other.length+'</summary>'+other.map(t=>taskRow(t,b,true,active)).join('')+'</details>':'';
    return section('解锁任务',taskEvidence(b,rows)?rows.filter(t=>t.ready).length+' / '+rows.length+' 可用':rows.length+' 项')+
      '<div class="taskDeck">'+taskRow(first,b,true,active)+rest+'</div>'+tour;
  }
  function mechanics(c,b){
    if(db.set!==19)return '';
    const traits=c.traits.map(t=>traitMap[t.name]).filter(t=>t?.rule);
    if(!traits.length)return '';
    const rows=traits.map(t=>{
      const n=b.traits[t.name];
      const line=t.rule.replaceAll('|',' · ');
      const tiers=t.tiers&&t.tiers!==t.rule?'<p>'+esc(t.tiers.replaceAll('|',' · '))+'</p>':'';
      return '<details data-rule="'+esc(t.id)+'"><summary>'+image('t',t.id,'traitIcon')+esc(t.name)+'<small>'+esc(t.numList?.replaceAll('|',' / ')||'')+'</small>'+
        (n?'<em>已读 '+esc(n)+'</em>':'')+'</summary><p>'+esc(line)+'</p>'+tiers+'</details>';
    }).join('');
    return section('羁绊机制','DataTFT')+'<div class="traitRules">'+rows+'</div>';
  }
  function rule(id){
    const row=$$('.traitRules details').find(el=>el.dataset.rule===id);
    if(!row)return;
    row.open=true;
    row.scrollIntoView({block:'center'});
    row.querySelector('summary').focus({preventScroll:true});
  }
  function paint(c,b,fresh=false,restore=null){
    const wrap=$('#guideScroll'),header=$('#guideBar');
    const playing=tab==='live'&&Coach.inGame()&&Coach.current()?.r.c.compId===c.compId;
    const nextShop=b.shop.join(',');
    const commentary=SeasonBook.guide(db,c);
    const active=playing?Coach.current():null;
    const waiting=!!active?.awaitingHex||E.missingConditions(db,c,b).length>0;
    const currentPhase=guidePhase(c,b,waiting,commentary);
    const origin=playing&&currentPhase?guideOrigin(commentary,currentPhase,b):'';
    const guard=playing&&currentPhase?guideGuard(b):'';
    const routeKey=active&&!waiting?JSON.stringify([active.play.adjustment,active.play.adapt?.seek,active.play.tempo.roll,active.route.target,active.route.focus,!!active.play.tempo.purchase]):'';
    const saved=Roster.source(c);
    const key=JSON.stringify([artRev,playing,waiting,active?.awaitingHex?.title,currentPhase,origin,guard,c.compId,Mains.has(c),Mains.pinned(c),c.archive?.updated,saved?.archive.updated,b.lock,b.units,!!b.shop.length,b.traits,b.economy.level,Season.forComp(c,b),b.tours,
      c.archive?.favorite,c.archive?.pinned]);
    if(!fresh&&lastView===key&&lastData===db){
      if(playing){
        Match.paint(active);
        if(!waiting)updateAdvice(active);
        const hint=$('#compRoute');
        if(hint&&hint._route!==routeKey){
          const open=hint.querySelector('.reason')?.open;
          hint.innerHTML=planHint(c,b,true);hint._route=routeKey;
          if(open)hint.querySelector('.reason').open=true;
        }
      }
      if(nextShop!==shopKey){
        shopKey=nextShop;
        for(const tile of $$('#guideScroll .lineup .hero')){
          const id=tile.dataset.id,buy=tile.querySelector('.tick.buy');
          const available=!waiting&&b.shop.includes(id)&&!b.units.includes(id);
          if(!available)buy?.remove();
          if(available&&!buy)tile.querySelector('.face').insertAdjacentHTML('beforeend','<span class="tick buy">+</span>');
        }
        const text=$('#needAtStage');
        if(text){
          const ids=Array.from($$('#stage .lineup .hero'),el=>el.dataset.id).filter(id=>!b.units.includes(id));
          ids.sort((a,d)=>Number(b.shop.includes(d))-Number(b.shop.includes(a)));
          text.textContent=ids.map(id=>short(heroes[id].name)).join('、')||'无';
        }
      }
      return;
    }
    const top=restore?.top??(fresh?0:wrap.scrollTop);
    const expanded=restore?.expanded??(fresh?new Set():expandedSections());
    shopKey=nextShop;lastView=key;lastData=db;
    const locked=b.lock===c.compId,mine=c.archive&&c.compId!=='imported';
    const lockCaption=locked?'取消锁定':Coach.inGame()?'本局使用':'锁定阵容';
    const lockAction=mine?action('useRoster','swords','本局使用 · '+c.name,c.compId,'primary',null,'本局使用'):
      tab==='library'&&!locked?'':Actions.button('class="outline" data-coach="lock" data-id="'+esc(c.compId)+'" aria-pressed="'+locked+'"',
        locked?'unlock':'lock',lockCaption+(!locked&&Coach.inGame()?' · '+c.name:''),null,lockCaption);
    const shownStage=restore?.phase??(fresh?undefined:shownPhase());
    const units=E.playable(c),chase=units.filter(h=>h.heroStarNum===3);
    const unlocks=db.set===19?'':units.filter(h=>heroes[h.heroId]?.unlock).map(h=>'<p><b>'+esc(short(h.heroName))+'</b>　'+esc(heroes[h.heroId].unlock)+'</p>').join('');
    const target=b.economy.level||Math.max(4,b.units.length);
    if(!manualStage||!c.steps?.[stepIndex]){
      manualStage=false;
      stepIndex=(c.steps||[]).reduce((k,s,i)=>Math.abs(s.peopleNum-target)<Math.abs(c.steps[k].peopleNum-target)?i:k,0);
    }
    $('#guide').dataset.comp=c.compId;
    const forget=c.imported&&Lineup.remembered?action('forgetCode','trash','忘记此分享码的本机名单，保留本局目标','','text'):'';
    const edit=action('editRoster','edit',saved?'编辑自定义阵容':'另存为自定义阵容',c.compId,'text',null,saved?'编辑':'另存');
    if(tab==='live'){
      const source=locked?'已锁定':playing?'推荐':'预览';
      header.innerHTML='<div class="liveTitle"><h1 id="guideName" title="'+esc(c.name)+'">'+esc(c.name)+'</h1><small>'+source+'</small></div>'+
        '<div class="guideActions">'+action('detail','book','在阵容库查看详情',c.compId,'text',null,'阵容详情')+
        (locked&&c.archive?edit:'')+forget+
        (mine&&locked?'':lockAction)+'</div>';
      const chips=units.map(h=>face(h,b.units.includes(h.heroId),!waiting&&b.shop.includes(h.heroId),h.isCarry)).join('');
      const tasks=waiting?'':missions(c,b,active);
      const reference=liveNotes(commentary,currentPhase);
      const hasRoute=!waiting&&(playing||b.lock||b.units.length)&&!c.imported&&(!c.archive||c.steps?.length);
      wrap.innerHTML=(playing?'<section id="matchPanel" aria-label="本局决策"></section>':'')+
        '<div class="gameGroup guideSummary"><div class="lineup">'+chips+'</div></div>'+
        (tasks?'<div class="gameGroup guidePlay">'+tasks+'</div>':'')+
        liveReference(reference,origin,guard)+
        (hasRoute?'<details class="gameGroup guidePlay gameRoute" data-play="route"><summary>运营与过渡</summary>'+
          (c.archive?'':'<div id="compRoute">'+planHint(c,b,playing)+'</div>')+
          (c.steps?.length?'<div id="stage"></div>':'')+'</details>':'');
    }else{
      const opening=E.openingPlan(db,c,heroes);
      const notes=SeasonBook.guideHTML(commentary,esc,currentPhase);
      header.innerHTML=action('guideBack','back','返回阵容库')+
        (c.archive?'<span class="rosterEmblem">'+icon('book')+'</span>':'<span class="tier '+esc(c.tier)+'">'+esc(c.tier||'–')+'</span>')+'<h1 id="guideName" title="'+esc(c.name)+'">'+esc(c.name)+'</h1>'+
        (locked?'<small>已锁定</small>':playing&&!b.lock?'<small>推荐</small>':'')+'<div class="guideActions">'+
        (c.archive&&(Object.keys(c.archive.stages).length||c.archive.boards)?action('guideJump','board','定位到阶段站位与出装','','text'):'')+
        edit+(mine?Roster.flags(c):c.imported?forget:action('guideJump','board','定位到成型站位与出装','','text')+
        action('source','link','在 DataTFT 查看原页',c.compId,'text',null,'查看原文'))+
        Mains.button(c)+lockAction+(c.archive?'':copyButton(c,true))+'</div>';
      wrap.innerHTML='<div class="guideSummary"><div class="row">'+stats(c)+
        (c.imported?'':'<span class="smallnote">'+(Number.isFinite(c.sampleCount)?num(c.sampleCount)+' 局'+(c.sampleCount<50?' · 小样本':''):'攻略阵容')+'</span>')+'</div>'+
        '<div class="lineup">'+units.map(h=>face(h,b.units.includes(h.heroId),!waiting&&b.shop.includes(h.heroId),h.isCarry)).join('')+'</div>'+
        traitsHTML(c,b,true)+(c.conditions.length?'<div class="guideFlag">需强化　'+esc(requirements(c))+'</div>':'')+
        (chase.length?'<div class="guideFlag">追三星　'+esc(names(chase))+'</div>':'')+'</div>'+
        '<div class="guideColumns"><div class="guidePlay">'+Roster.notes(c,section)+
        (c.kind==='guide'?'<div data-guide-notes>'+guideCommentary(c,notes)+'</div>':'')+(waiting?'':missions(c,b,active))+(waiting||c.archive&&(!c.archive.carry||Season.blueprint95(db,c))?'':section('运营思路','本地推算',true)+'<div id="compRoute">'+planHint(c,b,playing,opening)+'</div>')+
        (c.imported?'':c.steps?.length?section('过渡与变阵','对局样本')+'<div id="stage"></div>':
          opening?section(opening.ids.length+' 人口过渡','DataTFT 攻略示意')+grid(c.opening):'')+'</div>'+
        '<div class="guideBuild">'+(c.archive?Roster.positions(c,section,grid,equipment):c.imported?'':section('成型站位','DataTFT')+guideBoard(c)+equipment(c,units))+
        (c.augments?.length?section('常见强化','DataTFT')+'<div class="chipwrap">'+c.augments.map(a=>'<span class="chip">'+esc(a)+'</span>').join('')+'</div>':'')+
        (unlocks?section('解锁条件','DataTFT')+'<div class="describe">'+unlocks+'</div>':'')+mechanics(c,b)+
        (c.archive?'':c.gameCode?'<details class="guideCode"><summary>阵容码</summary><code>'+esc(c.gameCode)+'</code></details>':'<p class="smallnote">暂无阵容码</p>')+
        '</div></div>';
      LibrarySync.diagram();
    }
    if(playing)Match.paint(active);
    if($('#compRoute'))$('#compRoute')._route=routeKey;
    if(shownStage!=null)Roster.showStage(+shownStage);
    route(!manualStage);
    $$('#guide details').forEach(el=>{el.open=expanded.has(keyOf(el));});
    wrap.scrollTop=top;
  }
  function choose(type,index){
    const c=current();
    if(!c)return;
    const stage=type==='stage';
    if(!(stage?c.steps[index]:c.steps[stepIndex]?.builds[index]))return;
    const expanded=$('#stage details')?.open;
    manualStage=true;
    if(stage)stepIndex=index;else buildIndex=index;
    route(stage);
    if(expanded&&$('#stage details'))$('#stage details').open=true;
  }
  function jump(){
    const wrap=$('#guideScroll');
    const build=$('.guideBuild');
    if(!build)return;
    const offset=build.getBoundingClientRect().top-wrap.getBoundingClientRect().top;
    wrap.scrollTop=offset>40?wrap.scrollTop+offset:0;
  }
  function leave(){
    if(!selected)return;
    selected='';lastView='';lastData=null;manualStage=false;
    LiveDesk.guide(false);
    $('#guide').hidden=true;
    $('#guideBar').replaceChildren();
    $('#guideScroll').replaceChildren();
    delete $('#guide').dataset.comp;
  }
  // Keep view preferences only. Always repaint the details from the current
  // board and roster, never restore old advice or overwrite a changed lock.
  function suspend(){
    const listTop=selected?returnTop:$('#list').scrollTop;
    const snapshot=selected?{id:selected,following,stepIndex,buildIndex,manualStage,listTop,
      lock:boardNow().lock,custom:Lineup.custom,top:$('#guideScroll').scrollTop,
      phase:shownPhase(),expanded:expandedSections()}:null;
    if(tab==='live')liveView=snapshot;
    else if(tab==='library')libraryView=snapshot;
    leave();
    return listTop;
  }
  function reset(libraryChanged=false){
    // Settlement and new matches only invalidate match details. A player
    // may still be reading the library while the game changes in the background.
    if(tab!=='library'||libraryChanged)leave();
    if(libraryChanged)libraryView=null;
    liveView=null;entered=false;following=false;suggested=false;
  }
  // A new imported board may replace an automatic recommendation. Keep
  // explicit browsing, a chosen stage and the current lock untouched.
  function preview(){
    if((liveView?.following&&!liveView.manualStage)||(selected&&following&&!manualStage))reset();
  }
  function back(){
    if(!selected)return;
    const id=selected;
    leave();
    const b=boardNow();
    if(tab==='live'&&(hasBoard(b)||b.shop.length))suggested=true;
    renderList(b);
    if(tab==='live'){LiveDesk.hide();return;}
    $('#list').scrollTop=returnTop;
    $$('#list article').find(el=>el.dataset.id===id)?.focus({preventScroll:true});
    Motion.enter($('#list'),-10,0);
  }
  function followTarget(id){
    if(tab!=='live'||dialog.open||Settings.visible())return;
    open(id);
  }
  function recommend(id){
    if(!suggested&&!selected&&tab==='live'&&!dialog.open&&!Settings.visible()){
      suggested=true;open(id,boardNow(),true);
    }
  }
  function open(id,b=boardNow(),follow=false,restore=null){
    if(tab==='review')showTab('live');
    const c=Lineup.find(id);
    if(!c){toast('当前版本暂无这套阵容');return;}
    if(dialog.open)closeModal();
    if(!selected)returnTop=restore?.listTop??$('#list').scrollTop;
    if(tab==='live'&&(hasBoard(b)||b.shop.length))suggested=true;
    following=follow;
    selected=id;manualStage=!!restore?.manualStage;buildIndex=restore?.buildIndex??0;
    if(restore)stepIndex=restore.stepIndex;
    LiveDesk.guide(true);
    $('#guide').hidden=false;
    paint(c,b,true,restore);
    if(!follow&&!restore)Motion.enter($('#guide'),12,0);
  }
  function observe(b,top){
    if(tab==='library'&&libraryView){
      const view=libraryView;
      libraryView=null;
      const currentCopy=view.id!=='imported'||view.custom===Lineup.custom;
      if(!selected&&currentCopy&&Lineup.find(view.id))return open(view.id,b,false,view);
    }
    if(tab==='live'&&liveView){
      const view=liveView;
      liveView=null;
      const sameTarget=view.lock===b.lock&&view.custom===Lineup.custom;
      const followNew=top&&top.c.compId!==view.id&&(Coach.inGame()||view.following&&!view.manualStage);
      if(sameTarget&&!followNew&&!selected&&!mismatch&&Lineup.find(view.id)&&
         (entered||!Coach.inGame()))return open(view.id,b,view.following,view);
      if(!sameTarget&&!mismatch&&!TargetScan.pending&&b.lock&&Lineup.find(b.lock)){
        entered=entered||Coach.inGame();
        return open(b.lock,b);
      }
      if(followNew&&entered&&Coach.inGame()&&!state.held&&!TargetScan.pending)return open(top.c.compId,b,true);
    }
    if(!TargetScan.pending&&top&&tab==='live'&&Coach.inGame()&&!dialog.open&&!Settings.visible()&&!state.held){
      // The game pane always belongs to the current plan. A manual stage
      // pins a population for that team only, never the team itself.
      if(!entered||selected!==top.c.compId){
        entered=true;suggested=true;open(top.c.compId,b,true);return;
      }
    }
    if(selected){
      const c=current();
      if(!c)leave();else paint(c,b);
      return;
    }
    if(TargetScan.pending||suggested||!top||tab!=='live'||dialog.open||Settings.visible()||state?.held||source==='replay')return;
    // A patch leaderboard by itself is never a match. Respect an explicit return to the list.
    const matched=top.matched.length||top.overlap.length||top.gears.some(e=>e.type!=='part')||top.common.length;
    if(b.lock||matched)open(top.c.compId,b,!b.lock);
  }
  function hero(id,context){
    const h=heroes[id];
    if(!h)return;
    if(picker&&dialog.open&&$('#pickerInput')){
      pickerReturn={body:[...modal.childNodes],top:dialog.scrollTop};
    }
    const b=boardNow();
    const compId=context||selected||b.lock||(hasBoard(b)?result[0]?.c.compId:'');
    const c=Lineup.find(compId);
    const unit=c&&E.playable(c).find(m=>m.heroId===id);
    const row=db.heroStats?.[id];
    const equips=(c?.equips||[]).filter(e=>e.heroId===id&&items[e.equipId]);
    const global=(row?.recommendedEquips||(h.recommended||[]).map(equipId=>({equipId}))).filter(e=>items[e.equipId]);
    const chosen=equips.length?equips:global.slice(0,3);
    const labels=h.traits.map(name=>'<span>'+(traitMap[name]?image('t',traitMap[name].id,'traitIcon'):'')+esc(name)+'</span>').join('');
    const role=unit?.isCarry?'主 C':unit?.isSubCarry?'副 C':unit?.isCore?'核心':'';
    const metadata=[unit&&c.name,role,unit?.heroStarNum===3?'追三星':'',h.role].filter(Boolean).map(esc).join(' · ');
    const rate=(field,decimals=2,suffix='%')=>Number.isFinite(row?.[field])?row[field].toFixed(decimals)+suffix:'–';
    const metrics=[['前四率',rate('top4Rate')],['登顶率',rate('topRate')],['均排',rate('avgPlacement',2,'')],['三星率',rate('threeStarRate')]];
    const stats=row?'<div class="heroStats">'+metrics.map(([n,v])=>'<div><small>'+n+'</small><b>'+v+'</b></div>').join('')+'</div>':'';
    const itemRows=chosen.map(e=>{
      const item=items[e.equipId];
      const parts=[item.synthesis1,item.synthesis2].map(k=>items[k]).filter(Boolean);
      const recipe=parts.length===2?'<div class="recipe">'+parts.map(p=>'<span title="'+esc(p.name)+'">'+image('i',p.id)+esc(p.name)+'</span>').join('<i>+</i>')+'</div>':'';
      const owned=b.items.includes(item.id);
      const pool=b.items.slice();
      const craft=parts.length===2&&parts.every(p=>{const i=pool.indexOf(p.id);if(i<0)return false;pool.splice(i,1);return true;});
      const state=owned?'已持有':craft?'可合成':'';
      return '<div class="heroItem" data-item="'+esc(item.id)+'">'+image('i',item.id)+
        '<div><strong>'+esc(item.name)+'</strong>'+(state?'<em>'+state+'</em>':'')+'<small>'+esc(item.basicDesc||item.type||'')+'</small></div>'+
        recipe+(item.descText?'<details><summary>效果</summary><p>'+esc(item.descText)+'</p></details>':'')+'</div>';
    }).join('');
    const alternatives=global.filter(e=>row||!chosen.some(a=>a.equipId===e.equipId)).map(e=>{
      const item=items[e.equipId];
      const sample=Number.isFinite(e.sampleCount)?num(e.sampleCount)+' 局':'';
      const parts=[item.synthesis1,item.synthesis2].map(k=>items[k]?.name).filter(Boolean).join(' + ');
      return '<div title="'+esc([item.name,sample,parts,item.descText].filter(Boolean).join('\n'))+'">'+image('i',item.id)+
        '<span>'+esc(item.name)+'</span><small>'+sample+'</small></div>';
    }).join('');
    const caption=equips.length?'本阵容出装':row?'版本推荐出装':'图鉴推荐出装';
    const note=equips.length?'':unit?'该阵容未标注专属装备':row?'英雄统计':'';
    const stamp=row&&Number.isFinite(row.sampleCount)?' · '+num(row.sampleCount)+' 局':'';
    showModal('<div class="heroProfile"><div class="popupTitle">'+
      '<div class="heroPhoto" style="--price:'+accent[h.price]+'">'+image('h',id)+'</div><div class="heroIdentity"><h2>'+esc(h.name)+' <span>'+h.price+' 费</span></h2><div class="traits">'+labels+'</div></div>'+
      action('watch','star',Coach.watching(id)?'取消本局关注':'本局关注 · 商店标记',id,Coach.watching(id)?'text watching':'text')+
      action('heroSource','link','打开 DataTFT 图鉴',id,'text')+closeBtn+'</div>'+
      '<div class="heroMeta"><span>'+metadata+'</span><small>DataTFT · '+esc(db.version)+stamp+'</small></div>'+
      (b.tasks[id]?'<div class="taskDeck">'+taskRow(b.tasks[id],b,false,Coach.inGame()&&!Coach.refreshing()?Coach.current():null)+'</div>':'')+stats+
      (h.skill&&h.skillText?'<details class="heroSkill"><summary>'+esc(h.skill)+'<small>技能详情</small></summary><p>'+esc(h.skillText)+'</p></details>':'')+
      (itemRows?'<div class="heroTitle"><h3>'+caption+'</h3><small>'+esc(note)+'</small></div><div class="heroItems">'+itemRows+'</div>':'<p class="smallnote">当前版本暂无出装数据</p>')+
      (alternatives?'<div class="heroTitle"><h3>'+(row?'版本常用装备':'图鉴推荐出装')+'</h3><small>'+(row?'装备样本数':'')+'</small></div><div class="heroPopular">'+alternatives+'</div>':'')+
      (h.unlock&&!b.tasks[id]?'<div class="heroUnlock"><b>解锁</b>'+esc(h.unlock)+'</div>':'')+'</div>');
  }
  function returnToPicker(){
    if(!pickerReturn)return false;
    modal.replaceChildren(...pickerReturn.body);
    dialog.scrollTop=pickerReturn.top;
    pickerReturn=null;
    return true;
  }
  return {open,guidesChanged,back,choose,jump,rule,observe,suspend,reset,clearLibraryView:()=>{libraryView=null;},preview,hero,followTarget,recommend,returnToPicker,active:()=>!!selected};
})();

'use strict';
const Coach=(()=>{
  let config={enabled:false},book={entries:[],count:0},ui='',last=null,scout=0,scoutTimer=0,lookupTimer=0;
  let reviewProgress=null,request=0,inflight=0,busy=false,nextReview=null,scheduled=0,errCount=0,lastSent='',answer='',answerFor='',report='',calls=0,elapsed=0;
  let boardMark=null,askedSerial,askedMarks='',markRequest=0,lastShown=0,shownCount=0;
  let lastAiKey='',responseCalls=0,responseEffort='',answerChoice='';
  let guideText='',guideRevision=0;
  const reviewedCards=new Set();
  let runInfo='',cancelled=0;
  let chosenHero=-1,slot=0,category='基础装备',sample=[],totalLearned=null;
  let custom,lock,inventory,augments,choices,rivals,confirmed,traitFocus;
  const taskLog=Season.tracker(),returnPlan=Smeech.returns(),watch=new Set();
  let dirty=false,events=[],history=[],serial=0,targetOrder=0;
  const watching=id=>watch.has(id);
  let rollWindow=null,observedTraits=null,scoutRequest=0,scoutSession=0;
  const intel=Tempo.scouting(),teamChoices=TeamChoice.tracker(),scoutTurns=ScoutTurn.tracker();
  const scoutCells=ScoutCells.tracker();
  const scoutPrefix='正在查看对手 · ';
  let sight=null;
  function clearSight(){
    if(!sight)return;
    const {timer,text}=sight;
    clearTimeout(timer);sight=null;
    if(signal===text){signal='';lastBoard='';setStatus();}
  }
  function clearIntel(){clearSight();intel.reset(++scoutSession);scoutCells.reset(scoutSession);scoutTurns.clear();}
  function scoutScope(){
    return {session:scoutSession,round:auto.round,layout:ScoutCells.layout(auto),atMs:Date.now(),
      manual:hasManualInput(),preview:source!=='live'||!live||!$('#autoScout').checked};
  }
  function scoutEvidence(){return scoutCells.read(scoutScope());}
  function recentSightings(){
    const evidence=scoutEvidence();
    if(evidence.stars.length){
      const list=evidence.stars.slice(0,4).map(p=>['','一星','两星','三星'][p.star]+heroes[p.id].name);
      return evidence.observed+' 看到'+list.join('、')+'，还不能确认是哪一家。';
    }
    const seen=!beforeScout&&$('#autoScout').checked&&intel.read(auto.round).seen;
    return seen?'上次侦察在 '+seen.observed+' 看到'+unitList(seen.units.slice(0,4))+'，还不能确认是哪一家。':'';
  }
  let signals,agenda,settling=null,beforeScout=false;
  function scouted(f,held){
    if(!state?.board?.match||!live||source!=='live')return;
    agenda.forgetDisplay();
    signals.interrupt();cancelPending();clearTimeout(scheduled);
    clearTimeout(sight?.timer);sight=null;
    dirty=true;beforeScout=true;state.held=true;signal=scoutPrefix+'暂留己方棋盘';
    Journal.interrupt();
    if($('#autoScout').checked&&!held&&f.round===auto.round&&!f.roundHeld&&!f.replay&&!f.fromPaste&&!f.seasonMismatch){
      const seen=scoutCells.observe(db,f,scoutScope());
      if(seen===false)scoutTurns.clear();
      else scoutTurns.observe(seen);
      // Until the owner can be verified independently, a roster and a rank
      // cannot prove which player we saw, or whether this is another player.
      if(seen){
        const row=Playbook.scout(db,f,f.round);
        if(row)intel.observe({...row,units:seen.stars.map(p=>p.id)},{round:auto.round,session:scoutSession});
        const pair=!auto.roundHeld&&!auto.combat&&!auto.draft&&!auto.rolling&&!auto.choices?.length&&ScoutCells.screenPair(db,f);
        signal=pair?'对手'+pair:scoutPrefix+recentSightings();
        sight={text:signal,timer:setTimeout(clearSight,5000)};
      }
    }else{scoutTurns.clear();scoutCells.clear();}
    render();Timeline.stale('查看对手');
  }
  function toggleWatch(id,button){
    if(!heroes[id])return;
    if(watch.has(id))watch.delete(id);
    else if(watch.size<10)watch.add(id);
    else return toast('最多关注 10 个弈子');
    button.classList.toggle('watching',watch.has(id));
    Actions.set(button,'star',watch.has(id)?'取消本局关注':'本局关注 · 商店标记');
    button.setAttribute('aria-pressed',String(watch.has(id)));
    if(watch.has(id))Motion.reward('watch',id);
    else Motion.pulse(button.querySelector('svg'));
    renderList(boardNow());
  }
  // The secondary lookup stays local. On an unlock turn the main planner
  // searches for the goal, so defer ordinary one-card trials until opened.
  function traitChoices(){
    const s=last?.synergy;
    if(!onBoard()||!s?.safe||s.conflict||s.hold)return {rows:[],nearby:[]};
    const {b,r,traitReview,quest}=last;
    if(!s.byTrait)s.byTrait=Synergy.analyze(db,b,r.c,traitReview,watch)?.byTrait||[];
    if(!s.nearby)s.nearby=quest?[]:Synergy.nearby(db,b,r.c,traitReview,watch,s);
    return {rows:s.byTrait,nearby:s.nearby};
  }
  function markOptions(){
    if(!last||!$('#hudEnabled').checked||!$('#fieldMarks').checked||!realtime()||hasManualInput())return [];
    if(auto.choices?.length&&auto.choices.join()!==last.b.choices.join())return [];
    return Playbook.boardMarks(db,last);
  }
  function currentMark(){
    if(!boardMark||serial!==askedSerial||!answer||answerFor!==last?.signature)return;
    const options=markOptions();
    if(!options.length||JSON.stringify(options)!==askedMarks)return;
    const title=answer.split('\n')[0],h=heroes[boardMark.id];
    if(boardMark.kind==='deploy'&&title!==last.play.transfer?.step||
      boardMark.kind==='shop'&&(!h||title!=='拿下'+h.name+' · '+h.price+' 金')||
      boardMark.kind==='augment'&&title!=='选第 '+boardMark.slot+' 项 · '+db.hex[boardMark.id]||
      ['position','equip','bench'].includes(boardMark.kind)&&title!=='先留钱，不刷新')return;
    return Playbook.checkedMark(db,last,boardMark,options);
  }
  // Extra labels are for the main window only. Keep the tool's strict
  // ID-only payload unchanged across the native bridge.
  function recordMark(){
    const checked=currentMark();
    if(!checked)return;
    const m={...checked,request:markRequest,shown:markRequest===lastShown};
    if(m.kind==='bench')return {...m,slot:last.b.pieces.find(p=>p[0]===m.id)[1]+1};
    if(m.kind==='augment')return {...m,name:db.hex[m.id]};
    const {quest,play}=last;
    if(m.kind==='deploy'){
      const back=quest?.ready&&quest.transfer&&quest.tenth!==m.id;
      return {...m,slot:play.transfer.slot+1,verb:back?'换回':m.off?'上场':'补位'};
    }
    if(m.kind==='shop'&&m.id===quest?.completion){
      const trial=quest.projection?.best;
      if(trial?.affordable&&!trial.adds.length&&trial.remove.length===1&&Smeech.overlay(last)?.buy)
        return {...m,after:trial.remove[0]};
    }
    return m;
  }
  // Only the native game window can attest that the marker reached its
  // visible layer. These counters live just for this match, never in storage.
  function markState(plan){
    const hud=$('#hudEnabled').checked,enabled=$('#fieldMarks').checked;
    const waiting=last?.awaitingHex&&onBoard()?last.awaitingHex:null;
    const summary=!hud?'需开启置顶':!enabled?'':waiting?'待核对强化':!config.enabled?'本地提示':
      shownCount?'本局已标 '+shownCount+' 次':!last||!onBoard()?'等待棋盘':
      plan?.mark?'等待显示':'本局未标';
    const reason=!hud?'开启 AI 置顶后，浮层会跟随游戏窗口。':!enabled?'浮层已关闭。':
      waiting?waiting.title+'，已暂停来牌提示和浮层标记。':!config.enabled?'实时 AI 未开启，仅显示本地基础提示。':
      !last||!onBoard()?'等待前台的己方棋盘。':hasManualInput()?'手动校正期间暂停 AI 标记。':
      last.b.combat?'战斗中暂时收起浮层。':last.b.rolling?'正在核对新商店。':
      plan?.mark&&lastShown!==plan.markRequest?'已核对建议，等待游戏窗口显示。':
      shownCount?'本局已显示 '+shownCount+' 次 AI 标记。':'本局尚未显示 AI 标记。只标出已核对的动作。';
    const hint=$('#fieldMarkStatus'),badge=$('#gameMarkState');
    if(hint&&hint.textContent!==reason)hint.textContent=reason;
    if(badge&&badge.textContent!==summary)badge.textContent=summary;
  }
  function updateOverlay(){
    const plan=overlayPlan();
    markState(plan);
    if(!native)return;
    if(!plan){
      // A quick shop read can overtake a manual lock. Retire only the
      // inherited watch list; the next full board owns all new advice.
      if(last?.awaitingHex&&dirty&&live&&source==='live'&&validFrame()&&!TargetScan.pending)
        send('targets',{serial,targetOrder:++targetOrder,round:last.b.round,waitingForHex:true,
          heading:'核对阵容中',targets:[],hints:[],fieldMarks:false,rollHold:true});
      return;
    }
    if(realtime()&&$('#hudEnabled').checked&&secondsLeft()>8){
      plan.decisionToken=agenda.expect(Outlook.waiting(last,plan),serial,plan.decisionToken);
    }
    send('targets',{...plan,targetOrder:++targetOrder});
  }
  function overlayPlan(){
    if(!last||!onBoard())return;
    const {b,r,route,task,recruits,picks,swap,play,quest}=last,targets=[],hints=[];
    if(last.awaitingHex){
      // Replacing the complete target list also withdraws fast shop hints,
      // sale markers and any rolling window from the previous direction.
      const {title,detail}=last.awaitingHex;
      return {serial,title:r.c.name,round:b.round,season:db.set,waitingForHex:true,heading:'核对阵容强化',step:title,ai:'',
        brief:{phase:'待核对',why:detail},targets,hints,fieldMarks:false,rollHold:true};
    }
    const heading=quest?.phase==='凑齐羁绊'&&quest.value!=null?'史密奇 · '+quest.count+' 羁绊':
      quest?.line||(play.transition.phase?play.transition.phase+' · '+(play.transition.carry?label(play.transition.carry):r.c.name):
        (b.lock?'已锁定 · ':'推荐 · ')+r.c.name);
    // Only present the visible review stage, checked recommendation and public explanation.
    const [title,...notes]=answer&&answerFor===last.signature&&realtime()?answer.split('\n'):[];
    const progress=accept(inflight)?reviewProgress:null;
    const phase=progress?.phase||(b.combat?'战斗中':b.rolling?'商店刷新中':'本地判断');
    const describe=(line,reviewed,extra)=>Playbook.brief(db,last,{
      phase:reviewed?'AI 已复核':phase,line,progress,reason:reviewed?notes.join(' '):'',
      title:reviewed?title:'',...extra
    });
    if(b.draft){
      const brief=describe(play.immediate,false,{phase:'选秀'});
      return {serial,heading,title:r.c.name,round:b.round,step:play.immediate,ai:'',targets,brief};
    }
    if(b.choices.some(Boolean)||auto.choices?.length){
      const pick=picks[0];
      const step=pick?.score?'第 '+(pick.i+1)+' 项 · '+pick.name:'';
      const brief=describe(title||step,!!title,{choosing:true});
      const mark=title?currentMark():undefined;
      return {serial,heading,title:r.c.name,round:b.round,step:play.refresh!=null?play.immediate:step,ai:title||'',targets,brief,
        season:db.set,manual:hasManualInput(),fieldMarks:$('#fieldMarks').checked,mark,markRequest:mark?markRequest:undefined};
    }
    if(b.funds.checking)return {serial,round:b.round,season:db.set,title:r.c.name,heading:'核对已选强化',
      step:'确认投资图标前，先不花钱',targets,hints,brief:describe('',false,{phase:'核对中'})};
    const full=E.benchFull(b);
    const wanted=new Set(recruits.filter(h=>!full||E.hasMerge(h)).map(h=>h.heroId));
    function add(id,priority){
      const h=heroes[id];
      const recruit=wanted.has(id)&&(!quest||quest.ready||quest.recruit.includes(id))&&(!b.tasks[id]||b.tasks[id].ready);
      if(h&&!targets.some(t=>t.id===id))targets.push({id,name:label(id),price:h.price,priority,recruit});
    }
    for(const id of watch)add(id,true);
    for(const h of recruits)add(h.heroId,h.heroId===last.review?.carry||!!E.core(h)||E.hasMerge(h)||h.role==='解锁'||h.role==='已解锁');
    const look=E.unique([...(last.synergy?.best?.missing||[]),...(quest?.projection?.singles||[])]);
    if(last.synergy?.goal&&!quest?.met)for(const id of look)add(id,true);
    if($('#fieldMarks').checked&&!b.combat&&!b.rolling){
      for(const m of play.move.bench){
        if(!['上场','可卖','解锁'].includes(m.flag))continue;
        const piece=b.pieces.find(p=>p[1]===m.slot);
        const x=piece?.[3]??261+Math.round(m.slot*58.8);
        const y=piece?.[4]!=null?Math.min(763,piece[4]+109):754;
        hints.push({x,y,label:m.flag,key:m.flag==='上场'});
      }
      const p=(!quest||quest.ready||quest.early&&last.review?.personal)&&play.layout.positions.find(p=>p.carry);
      if(p){
        const x=500+(p.col-4)*(57+p.row*2)+(p.row%2?-14:14);
        hints.push({x,y:361+65*p.row,label:label(p.id),key:true});
      }
    }
    const step=swap?'考虑 '+swap.name+' · '+swap.reason:task?.fromPanel&&!task.ready?label(task.id)+' · '+(task.next||task.note):
      (r.pressure>=1.5?route.later:b.combat?'下轮 · '+route.next:route.next);
    const saving=(play.tempo.saving||play.tempo.bank||play.tempo.checkpoint||play.tempo.hold)&&!b.combat&&!b.rolling&&!quest&&!swap;
    const seek=play.tempo.roll?.max?label(play.tempo.roll.id):play.transition.find.slice(0,2).map(label).join('、');
    const ai=title==='先留钱，不刷新'?(saving?play.tempo.action:seek?'留钱 · 看'+seek:title):title||'';
    const watchIds=b.combat?[]:saving?E.unique([...watch,...play.transition.find])
      .filter(id=>targets.some(t=>t.id===id&&(t.recruit||watch.has(id)))).slice(0,2):
      E.unique([...watch,...look,...play.transition.find,...targets.filter(t=>t.recruit).map(t=>t.id)])
        .filter(id=>targets.some(t=>t.id===id)).slice(0,3);
    const watchNames=watchIds.map(label);
    const watchLine=!b.combat&&watchNames.length?'留意 · '+watchNames.join('、'):'';
    const important=swap||b.combat||b.rolling;
    const local=!saving&&seek&&!play.transfer&&!play.tempo.compare&&play.immediate===play.tempo.action&&!r.offer&&play.immediate.length+seek.length<=17?
      play.immediate+' · 看'+seek:play.immediate;
    const trial=!important&&!quest&&!ai&&!r.offer?.budget&&!play.transfer&&!play.sell&&
      (b.traitFocus||local===play.mission)&&Synergy.reminder(db,b,last.synergy,task);
    const action=trial?.step||(b.rolling&&watchLine?watchLine:quest&&(!quest.ready||quest.transfer)?quest.step:important?step:local);
    const taskBuy=quest?.recruit.some(id=>ai.startsWith('拿下'+heroes[id].name+' · '));
    const showAI=!swap&&(quest?.transfer?ai===quest.transfer.step:!quest||quest.ready||taskBuy);
    const transfer=!!play.transfer?.remove&&((showAI&&ai)||action)===play.transfer.step;
    const line=(showAI&&ai)||action;
    const icon=trial?{}:Playbook.overlayFocus(last,line);
    if(trial?.shopHero){
      const target=targets.find(t=>t.id===trial.shopHero);
      if(target&&!target.recruit)icon.shopHero=target.id;
    }
    const reviewed=showAI&&ai;
    const mark=reviewed&&currentMark();
    if(mark?.kind==='shop')icon.shopHero=mark.id;
    const hud=trial||(reviewed&&icon.shopHero)?undefined:Playbook.hudPlan(db,last,showAI?title||'':'');
    if(hud?.pace?.pairReserve)add(hud.pace.pairReserve,false);
    if(mark?.kind==='deploy'||mark?.kind==='shop')hints.length=0;
    if(hud&&!icon.shopHero){
      const pace=hud.pace;
      const target=pace?.kind==='roll'?pace.id:pace?.kind==='level'?pace.fill:'';
      icon.portrait=icon.portrait||hud.change?.add||hud.gear.find(g=>g.mode!=='save')?.to||target;
    }
    if(!quest&&!b.combat&&!b.rolling&&task?.fromPanel&&!task.ready&&line===step&&!swap)icon.portrait=task.id;
    const assist=!quest&&!icon.shopHero&&line===play.transfer?.step&&
      (!last.outside||task?.id===b.traitFocus||task?.fromPanel&&!task.reading?.stale)&&
      Synergy.matchesChange(last.synergy,task,hud?.change);
    const unlock=assist?{kind:'assist'}:(!icon.shopHero||!quest?.dynamic||icon.shopHero===quest.completion)?
      Smeech.overlay(last,hud):undefined;
    if(unlock?.kind==='draw')icon.shopHero=unlock.id;
    // Let native derive the progress unit, threshold and evidence from the
    // current catalogue and its own frame. The selected objective is an ID.
    const goal=quest?b.tasks['7552']:task;
    const relevant=icon.shopHero?unlock?.kind==='draw'||!quest?.dynamic&&(
      (quest?.display||quest?.ids)?.includes(icon.shopHero)||last.synergy?.goal===goal?.id&&last.synergy?.best?.missing.includes(icon.shopHero)):
      !hud?.change||!!quest||assist;
    const missionId=relevant&&!b.combat&&!b.rolling&&goal&&!goal.ready&&!goal.blocked&&
      (quest||goal.id===b.traitFocus||!last.outside||goal.fromPanel&&!goal.reading.stale)?goal.id:undefined;
    const savingNow=saving&&['save','bank','plan','hold'].includes(hud?.pace?.kind)&&!hud.change&&!hud.gear.length;
    const objective=savingNow?b.economy.level+' 级过渡'+(watchNames.length?' · 留意'+watchNames.join('、'):''):
      !relevant?r.c.name:quest&&!quest.ready?'史密奇 · '+(transfer&&quest.phase==='8 级 → 9 级'?'升九过渡':quest.phase):heading;
    const manual=hasManualInput();
    const brief=describe(line,reviewed,{trial,hud,shopHero:icon.shopHero,missionId,watchIds,manual});
    const note=last.scout;
    const scoutHint=note&&$('#autoScout').checked&&scoutTurns.active(note.token)&&realtime()&&
      secondsLeft()>=(note.returned?5:12)&&!brief.insight&&!manual&&!mark&&!missionId&&
      !trial&&!icon.shopHero&&!hud?.change&&!hud?.gear.length&&
      (['save','hold','wait','later'].includes(hud?.pace?.kind)||hud?.pace?.kind==='level'&&!hud.pace.now&&!hud.pace.fill)?
      {id:note.id,alt:note.alt,token:note.token,detail:note.detail,returned:!!note.returned}:undefined;
    if(scoutHint)brief.insight=note.compact||note.title;
    const fill=play.tempo.fill;
    const nextFill=fill&&hud?.pace?.fill===fill.id?
      {id:fill.id,level:fill.level,slot:fill.slot+1,star:fill.star,row:fill.row,col:fill.col}:undefined;
    const roll=play.tempo.roll,rollStop=roll?.stopped?{id:roll.id,keep:roll.keep}:undefined;
    const rollScope=JSON.stringify([r.c.compId,b.lock,b.goal,Mains.stamp(r.c)]);
    const rollHold=!!(swap||b.combat||quest&&!quest.ready||play.transfer||play.tempo.late||play.tempo.compare?.chosen==='hold');
    const deployCell=(!mark||mark.kind==='deploy'&&!mark.off)&&$('#fieldMarks').checked?Playbook.deployCell(b,play,hud):undefined;
    return {serial,title:r.c.name,heading:objective,brief,scoutHint,missionId,manual,season:db.set,
      rollScope,rollHold,rollStop,deployCell,decisionToken:Journal.token(),
      augments:b.augments,investmentGroup:b.investmentGroup,fieldMarks:$('#fieldMarks').checked,nextFill,
      ...icon,hud,unlock,mark:mark||undefined,markRequest:mark?markRequest:undefined,markName:mark?heroes[mark.id].name:undefined,transfer,watchIds,watch:watchLine,rolling:b.rolling,round:b.round,step:action,ai:showAI?ai:'',targets,hints};
  }
  function logOutcome(request,status){
    if(native&&$('#matchLog').checked)send('matchOutcome',{request,status});
  }
  function cancelPending(){
    if(!busy||!inflight||cancelled===inflight)return;
    cancelled=inflight;
    logOutcome(inflight,'cancel');
    invoke({type:'cancelCoach',request:inflight}).catch(()=>{});
  }
  function reset(){
    guideText='';guideRevision=0;
    if(lock)Sounds.stopSalute();
    Mains.reset();teamChoices.reset();clearIntel();scoutTurns.reset();scoutRequest++;
    cancelPending();
    Timeline.clear(true);
    taskLog.clear();
    returnPlan.clear();
    beforeScout=false;signals=Tempo.tracker();agenda=Tempo.memory();settling=null;
    boardMark=null;askedSerial=undefined;askedMarks='';markRequest=lastShown=shownCount=0;reviewProgress=null;
    watch.clear();traitFocus='';dirty=false;history=[];events=[];rollWindow=null;observedTraits=null;
    custom={};lock='';inventory=null;augments=[];choices=null;rivals=Array(7).fill(null);confirmed=new Set();
    runInfo='';calls=0;nextReview=null;errCount=0;answer='';last=null;report='';answerFor='';lastSent='';lastAiKey='';reviewedCards.clear();sample=[];chosenHero=-1;
    clearTimeout(scheduled);clearTimeout(scoutTimer);scout=0;inflight=0;busy=false;
  }
  reset();
  const pageNames={overview:'运营',board:'棋盘',gear:'装备',hex:'强化',rivals:'同行'};
  const tools={read_state:'读盘',rank_comps:'阵容对比',economy_plan:'经济预算',compare_tempo:'节奏推演',compare_plans:'方案比较',plan_rounds:'回合规划',lookup_guide:'赛季资料',
    compare_traits:'羁绊对比',check_swap:'换人试算',unlock_routes:'解锁路线',validate_action:'动作校验',mark_board:'棋盘标记',mark_shop:'商店标记',mark_bench:'留牌标记',mark_augment:'强化标记'};
  const label=id=>short(heroes[id]?.name||'未知');
  const join=a=>a.filter(Boolean).join('、');
  const unitList=ids=>join(ids.map(label));
  const pickName=id=>items[id]?.name||'';
  const valid=id=>Lineup.find(id);
  const glyphs={overview:'chart',board:'board',gear:'gear',hex:'hex',rivals:'people',ref:'link',
    restore:'reset',applyNumbers:'check',manual:'edit',learn:'save',autoGear:'reset',clearGear:'trash',
    take:'check',addHex:'hexAdd',rate:'refresh',autoHex:'reset',clearHex:'trash',dropHex:'close',pause:'pause',
    saveRival:'save',scout:'timer',scoutPaste:'paste',cancelScout:'close',dropRival:'trash',
  };
  const categories={'基础装备':'grid','成型装备':'sword','光明武器':'sun','特殊装备':'star','神器装备':'gear','转职纹章':'shield','辅助装备':'cross'};
  const groupNames={'基础装备':'基础','成型装备':'成装','光明武器':'光明','特殊装备':'特殊','神器装备':'神器','转职纹章':'纹章','辅助装备':'辅助'};
  const captions={ref:'查看来源',restore:'恢复自动',applyNumbers:'应用',manual:'编辑持有',learn:'确认并记住',
    autoGear:'恢复自动',clearGear:'清空装备',addHex:'补记已选',rate:'重新评估',autoHex:'恢复自动',clearHex:'清空候选',
    pause:'暂停己方识别',saveRival:'记录阵容',scout:'3 秒后读对手',scoutPaste:'粘贴截图',cancelScout:'取消读取'};
  const act=(action,text,id='',cls='outline',glyph=glyphs[action],count,caption=captions[action])=>Actions.button(
    'class="'+cls+'" data-coach="'+action+'" data-id="'+esc(id)+'"',glyph,text,count,caption);
  const tip=t=>'<p class="assistNote">'+esc(t)+'</p>';
  const sourceLink=(url,label)=>act('ref','查看来源 · '+label,url,'text');
  function sourceRow(k,grouped=false){
    const edit=SeasonBook.canEdit(k.source)?Notebook.control('copy',k.id||'','edit','编辑策略'):'';
    const link=k.url?sourceLink(k.url,k.source+(k.date?' · '+k.date:'')):'';
    const guide=k.source===SeasonBook.guideSource?SeasonBook.guideHTML(SeasonBook.paragraphs(k.body),esc):'';
    return '<section class="sourceRow" data-kind="'+esc(k.source)+'"><div><strong>'+esc(SeasonBook.caption(k))+
      '</strong>'+(grouped?'':'<small>'+esc(k.source)+'</small>')+edit+link+'</div>'+(guide||'<p>'+esc(k.body)+'</p>')+'</section>';
  }
  const advice=(title,content,page)=>'<div class="adviceRow"><b>'+title+'</b><span>'+esc(content)+'</span>'+act(page,'查看'+pageNames[page],'','text','arrow')+'</div>';
  const itemAction=(action,id,item,name,cls)=>'<button class="'+cls+'" data-coach="'+action+'" data-id="'+esc(id)+'" aria-label="'+esc(name)+'">'+image('i',item)+'</button>';
  function merge(b){
    if(lock&&!valid(lock)){Sounds.stopSalute();lock='';}
    const economy={...auto.economy,...custom};
    if(custom.level!=null){
      delete economy.levelHeld;
      if(custom.level!==auto.economy?.level)delete economy.xp;
    }
    const pieces=E.readPieces(db,auto.pieces);
    const choice=choices??auto.choices??[];
    if(choice.some(Boolean)||auto.choices?.length||auto.draft)b.shop=[];
    b.draft=!!auto.draft;
    b.shopComplete=auto.shopComplete;
    Object.assign(b,{round:auto.round,events,combat:!!auto.combat,rolling:!!auto.rolling,economy,pieces,lock,goal:Settings.goal,items:(inventory??auto.items??[]).filter(id=>items[id]),augments,choices:choice,rivals,confirmed:[...confirmed],readings:taskLog.get()});
    Object.assign(b,signals.values(b.round));
    b.funds=Tempo.funds(db,b);
    Object.assign(b,Season.inspect(db,b));
    if(source==='live'&&traitFocus){
      const focused=b.tasks[traitFocus];
      if(focused?.reading?.done||focused?.marked||focused?.blocked||!focused)traitFocus='';
      else if(Synergy.rule(focused))b.traitFocus=traitFocus;
    }
    return b;
  }
  function overlay(f,board){
    for(const k of ['units','traits','shop','shopComplete','items','pieces','economy','vision','learned','inferred'])if(board[k]!=null)f[k]=board[k];
    if(auto.choices?.join()!=f.choices.join())choices=null;
  }
  function advance(data){
    clearSight();
    if(dirty||serial!==data.serial||data.rolling||scoutTurns.expired())lastBoard='';
    serial=data.serial;
    dirty=false;
    const f=data.frame;
    f.rolling=!!data.rolling;
    if(data.source!=='live'||data.held||!f.match||f.combat||f.draft||f.rolling||f.roundHeld||f.choices?.length||
      f.round!==auto.round||ScoutCells.layout(f)!==ScoutCells.layout(auto)){
      scoutCells.clear();
      scoutTurns.clear();
    }
    observedTraits=data.source==='live'&&!data.held?{...f.traits}:null;
    if(data.source==='live'&&f.match){
      if(beforeScout){beforeScout=false;lastBoard='';}
      if(!data.held)signals.observe(db,f);else signals.interrupt();
      augments=signals.values(f.round).augments;
      if(f.round&&f.round!==auto.round)events=[];
      if(f.events?.length)events=f.events.filter(e=>heroes[e.id]).slice(-4);
      if(!data.held&&!f.rolling&&Tempo.turn(f.round)!=null&&f.economy?.level&&!f.combat&&!f.draft&&!f.choices?.length){
        const {level,hp,gold}=f.economy;
        history=history.filter(h=>E.age(f.round,h.round)<=7);
        const prev=history.at(-1)?.round===f.round?history.pop():null;
        history=[...history.slice(-3),{round:f.round,level,hp:hp??prev?.hp,gold:gold??prev?.gold}];
      }
    }else{
      signals.interrupt();
      if(data.source!=='live'){history=[];events=[];signals=Tempo.tracker();augments=[];agenda=Tempo.memory();}
    }
    taskLog.observe(db,data.frame,data.source);
    if(data.source!=='live')returnPlan.clear();
    if(data.source==='clipboard')confirmed.clear();
    if(!data.frame.choices?.length&&auto.choices?.length)choices=null;
  }
  // Match the phase and length budget of Rig's current_guide. Prose stays
  // here: only the local revision participates in display validity. Updating
  // commentary alone must never change the paid review key or the request.
  function currentGuide(b,r){
    if(r?.c.kind!=='guide'||r.required.length||r.c.heroes.some(h=>b.tasks[h.heroId]?.blocked))return '';
    const phase=SeasonBook.guidePhase(b.round);
    const notes=phase&&SeasonBook.guide(db,r.c),primary=notes?.[phase];
    if(!primary)return '';
    const extra=notes[phase==='early'?'open':'core'];
    const include=extra&&extra!==primary&&[...primary,...extra].length<=320;
    return JSON.stringify([r.c.compId,phase,primary,include?extra:'']);
  }
  // A share code chooses a roster. It cannot confirm what the player picked.
  // A real candidate panel can identify the slot but still grants no action.
  function waitingForHex(b,r){
    if(!r)return;
    const ids=E.unique(E.missingConditions(db,r.c,b).filter(t=>t.type==='hex').map(t=>String(t.value)));
    if(!ids.length)return;
    const panel=auto.choices||[];
    const fresh=live&&source==='live'&&state?.board?.match&&!state.held&&!dirty&&!TargetScan.pending&&
      !b.combat&&!b.rolling&&!b.draft&&!auto.roundHeld&&Tempo.turn(b.round)&&Date.now()-state.time<=6500&&
      !hasManualInput()&&panel.length===3&&panel.every((v,i)=>v===b.choices[i]);
    const match=fresh&&ids.find(id=>db.hex[id]&&panel.includes(id)&&panel.filter(x=>db.hex[x]===db.hex[id]).length===1);
    const id=match||ids[0],slot=match?panel.indexOf(id)+1:0;
    const names=ids.map(k=>db.hex[k]||'指定强化').join('、');
    const title=slot?'第 '+slot+' 项 · '+db.hex[id]:'待核对强化 · '+names;
    const detail=slot?'目标阵容需要这项强化。选中后会自动核对，也可记为已选。':
      '保留本局目标，确认「'+names+'」后继续。已拿到可在对局工具的强化页补记。';
    const panelKey=slot?JSON.stringify([scoutSession,db.set,r.c.compId,b.round,slot,id,panel]):'';
    return {id,slot,title,detail,panelKey};
  }
  function confirmRequired(wait){
    return wait.slot?Actions.button('class="outline" data-coach="take" data-id="'+esc(wait.id)+
      '" data-required="'+esc(wait.panelKey)+'"','check','记为已选 · '+db.hex[wait.id],null,'记为已选'):'';
  }
  function pendingPlan(b,r,rows,awaitingHex){
    const {id,slot,title,detail}=awaitingHex;
    const picks=slot?E.choose(db,b,r,b.choices).filter(p=>p.id===id):[];
    const signature=JSON.stringify(['awaitingHex',db.set,db.version,b.round,r.c.compId,id,slot,title]);
    return {b,r:{...r,offer:null,buying:[]},rows,awaitingHex,picks,primary:title,operate:detail,
      play:{immediate:title,tempo:{},gear:{assigned:[],matches:[]}},route:{},recruits:[],records:[],
      context:{buyable:[],events:[]},signature,reviewKey:signature};
  }
  function knowledgeRecords(b,r,play){
    if(!hasEvidence(b)||!play.strategies)return [];
    const guide=book.entries.filter(k=>k.source==='运营参考'&&(!k.id||k.id===r.c.compId))
      .map(k=>({k,rank:play.strategies.findIndex(key=>k.signals?.includes(key))})).filter(x=>x.rank>=0)
      .sort((x,y)=>Number(!!y.k.id)-Number(!!x.k.id)||x.rank-y.rank)[0]?.k;
    return [
      ...(guide?[guide]:[]),
      ...play.strategies.map(key=>book.entries.find(k=>k.source==='教练策略'&&k.id===key)).filter(Boolean),
      ...book.entries.filter(k=>k.id===r.c.compId&&!['教练策略','运营参考',SeasonBook.guideSource].includes(k.source))
    ];
  }
  function plan(b,rows,commit=true){
    if(!rows.length){if(commit)teamChoices.clear();return null;}
    const r={...rows[0]};
    const waiting=waitingForHex(b,r);
    if(waiting)return pendingPlan(b,r,rows,waiting);
    const memory=Notebook.match(r.c,b);
    const goal=memory.find(n=>['safe','win'].includes(n.effect))?.effect;
    if(goal)b={...b,goal};
    const {level,gold,hp,xp}=b.economy,held=b.units;
    const route=E.route(b,r,rows,history);
    const carry=route.plan.lead,gate=b.tasks[carry.heroId];
    let review=E.transition(db,b,r);
    const traitReview=review;
    const previewOnly=source==='replay'||state?.held;
    let synergy=previewOnly?null:Season.synergies(db,b,r.c,review,watch);
    let quest=previewOnly?null:Season.smeech(db,b,r.c,review,synergy);
    if(commit&&!previewOnly&&live&&source==='live'&&!dirty&&!TargetScan.pending){
      const back=returnPlan.observe(db,b,r.c,quest,review,watch);
      if(back)quest=back;
    }
    if(quest?.dynamic&&!quest.projection&&synergy?.best)synergy={...synergy,options:[],best:null,hint:''};
    // An explicit unlock round takes precedence over a normal board switch.
    if(quest&&!quest.ready&&(level>=9||review?.index===2))review=null;
    const recruits=E.recruits(db,b,r,review,route);
    if(review?.personal&&!quest&&!route.focus){
      const finish=r.c.archive.boards[2];
      if(finish?.population)route.target=Math.max(level,Formation.threshold(finish));
      if(review.nextLevel)route.later=review.nextLevel+' 级核对'+review.nextPhase+'棋盘，接装人到场再换';
    }
    if(quest){
      if(quest.dynamic){
        route.target=level;
        if(!quest.met&&!quest.transfer)for(const h of recruits){
          if((E.core(h)||E.hasMerge(h))&&(!quest.full||E.hasMerge(h))&&(!b.tasks[h.heroId]||b.tasks[h.heroId].ready)&&
            !quest.recruit.includes(h.heroId))quest.recruit.push(h.heroId);
        }
      }else if(quest.remix){
        const stable=quest.ready&&level===9&&quest.display.every(id=>quest.field.includes(id))&&
          ['5564','5567'].every(id=>route.plan.byId.get(id)?.field)&&
          ['5553','4559','5559','3557'].filter(id=>route.plan.byId.get(id)?.field).length>=2;
        route.target=stable||level===10?10:9;
        if(!quest.ready&&level===8&&quest.prepare&&hp>35){
          const needed=quest.ids.filter(id=>!held.includes(id));
          route.levelReserve=heroes['7552'].price+needed.reduce((n,id)=>n+heroes[id].price,0);
        }
      }
      if(!quest.ready){
        route.next=quest.met?'等结算，确认史密奇已解锁':level>=9?'核对任务栏与场上羁绊':'保留任务牌，稳血上 9';
        route.later='确认解锁后再换回成型牌';
        route.rolls=0;
      }
      if(quest.remix||quest.dynamic){
        for(let i=recruits.length-1;i>=0;i--){
          const h=recruits[i];
          if(!quest.ready&&!quest.recruit.includes(h.heroId)||quest.full&&!E.hasMerge(h))recruits.splice(i,1);
        }
      }
      for(const id of quest.recruit){
        const existing=recruits.find(h=>h.heroId===id);
        if(existing&&(quest.remix||quest.dynamic))continue;
        if(existing){existing.role='解锁';continue;}
        if(!b.units.includes(id)||quest.remix&&E.mergeStar(b,id)===2)recruits.push({heroId:id,heroName:heroes[id].name,price:heroes[id].price,
          merge:0,...E.mergeInfo(b,id),role:id==='7552'?'已解锁':id===quest.tenth?'补位':id==='1563'||quest.early&&quest.display.includes(id)?'过渡':'解锁'});
      }
      const priority=h=>quest.remix||quest.dynamic?Number(h.heroId==='7552')*50+Number(E.hasMerge(h))*30+
        Number(h.heroId===quest.completion)*26+Number(!!E.core(h))*22+Number(quest.display.includes(h.heroId))*8+Number(h.heroId==='2551')*4:
        Number(quest.recruit.includes(h.heroId))*3+Number(h.isCarry===true);
      recruits.sort((a,b)=>priority(b)-priority(a));
    }
    if(!quest&&gate?.helpers?.length){
      for(const card of recruits)if(gate.helpers.includes(card.heroId))card.role='解锁';
      recruits.sort((a,b)=>E.mergePriority(b)-E.mergePriority(a)||Number(b.role==='解锁')-Number(a.role==='解锁'));
    }
    const full=E.benchFull(b);
    const availableCards=recruits.filter(h=>!b.funds.checking&&b.shop.includes(h.heroId)&&(!full||E.hasMerge(h))&&
      (!b.funds.protect||E.shopCost(gold,h.price,b.funds))&&
      (!quest||quest.ready||quest.recruit.includes(h.heroId)));
    r.offer=E.shopOffer(availableCards,gold,b.funds);
    if((quest?.remix||quest?.dynamic)&&!quest.transfer&&r.offer?.budget&&!b.combat&&!b.rolling){
      const h=r.offer.targets[0];
      quest.step=E.hasMerge(h)?h.heroName+E.mergeLabel(h):'先留'+h.heroName;
      quest.focus={shopHero:h.heroId};
    }
    const readyGear=row=>row.gears.filter(g=>g.type!=='part').length;
    const contested=r.contested.length,alts=lock?[]:rows.slice(1).filter(k=>!k.contested.length)
      .sort((a,b)=>readyGear(b)-readyGear(a)||b.score-a.score);
    const picks=E.choose(db,b,r,b.choices);
    const lead=picks[0];
    const current=live&&source==='live'&&!state?.held&&!b.combat&&!b.rolling&&!b.draft&&!b.choices.some(Boolean);
    if(current&&Tempo.turn(b.round)!=null&&state?.board?.match){
      if(commit)agenda.start(JSON.stringify([db.set,db.version,b.lock,r.c.compId,b.goal,Mains.stamp(r.c)]),b.round);
      b.priorTurns=agenda.previous();
    }
    const proposal=teamCandidate(b,r,rows,quest);
    const choice=commit?teamChoices.update(proposal):last?.choice?.key===proposal?.key?last?.choice:null;
    const swap=choice?.kind==='switch'?choice:null;
    const observed=current&&!hasManualInput()&&!swap&&!dirty&&!TargetScan.pending;
    const play=Playbook.plan(db,observed?b:{...b,previewOnly:true},r,rows,review,route,picks,history,watch,quest,recruits,current?rollWindow:null,synergy);
    if(commit&&current&&play.tempo.window)rollWindow=play.tempo.window;
    if(quest?.remix&&!quest.transfer&&!r.offer&&!b.combat&&!b.rolling){
      if(quest.ready&&play.tempo.roll?.max)quest.step=play.tempo.focus;
      if(play.tempo.upgrade&&!play.tempo.purchase&&level>=7)quest.step=play.tempo.action;
    }
    if(b.funds.checking&&!b.draft&&!picks.length){
      play.immediate=play.tempo.action;
      if(quest)quest.step=play.immediate;
    }
    if(quest&&!b.draft&&!picks.length){
      if(play.tempo.bank&&!quest.transfer)quest.step=play.tempo.action;
      play.mission=quest.step;
      if(quest.transfer||!quest.ready||!r.offer)play.immediate=quest.step;
      play.memory=[quest.line,quest.step,quest.detail,play.memory].join('。').slice(0,235);
    }
    play.preference=[...memory.slice(0,2).map(n=>Notebook.reminder(n,b)),Notebook.recall(r.c)].filter(Boolean).join('\n');
    const suggested=Season.focus(r.c,b);
    const mission=b.traitFocus===synergy?.goal&&b.tasks[b.traitFocus]||
      (Synergy.rule(suggested)&&!suggested.fromPanel&&b.tasks[synergy?.goal])||suggested;
    const goals=Season.forComp(r.c,b);
    if(review?.personal)for(const id of [...review.ids,review.waitingCarry]){
      if(b.tasks[id]&&!goals.includes(b.tasks[id]))goals.push(b.tasks[id]);
    }
    const outside=!!mission&&!goals.includes(mission);
    if(outside)goals.push(mission);
    if(quest?.recovery&&!goals.includes(b.tasks['7552']))goals.push(b.tasks['7552']);
    // Ashe is a transition unlock, absent from the final nine.
    if(quest?.remix&&quest.early&&b.tasks['2551']&&!goals.includes(b.tasks['2551']))goals.push(b.tasks['2551']);
    const task=quest?{...b.tasks['7552'],next:quest.step,note:quest.detail}:
      synergy?.hint&&mission?.id&&mission.id===synergy.goal?{...mission,next:synergy.hint,note:synergy.hint}:
      mission&&(!mission.ready||mission.reading?.fresh&&mission.next)?mission:null;
    const {tempo,transition}=play;
    const primary=lead?.score?'优先选第 '+(lead.i+1)+' 项 · '+lead.name:play.immediate;
    const spare=alts.find(a=>a.matched.length||readyGear(a));
    const economy=[tempo.action,tempo.budget].join('。');
    const operate=[transition.find.length?'优先留意 '+unitList(transition.find):'',
      (quest||level&&level+1>=route.target)&&transition.swap].filter(Boolean).join('。');
    const step=transition.temporary&&transition.temporary+'（'+transition.source+'）';
    const competition=contested?'可能有 '+contested+' 家同行。'+(spare?'备选 '+spare.c.name+'，可以复用'+(spare.matched.length?names(spare.matched.slice(0,2)):'现有装备')+'。':'观察主力来牌，必要时先保两星。'):
      rivals.some(t=>t&&E.rivalAge(b.round,t)<7)?'已记录的对手里未发现明显同行。':
      rivals.some(Boolean)?'暂无有效侦察，重新查看对手后再判断。':recentSightings()||'还没有记录对手。';
    const part=play.gear.draft.find(g=>g.now);
    const item=play.gear.assigned[0]?.tip||(part?'选秀留意 '+pickName(part.id)+'，可合 '+pickName(part.equipId):'');
    const records=knowledgeRecords(b,r,play);
    // No capture pixels, opponent names, preview vectors, API settings or window metadata.
    const context={
      history:history.filter(h=>h.round!==b.round&&E.age(b.round,h.round)<=7).slice(-3),prior_turns:b.priorTurns||[],
      streak:b.streak,streak_manual:b.streakManual,investment_group:b.investmentGroup,
      scouts:Tempo.scouts(E,b,r),events:b.events.filter(e=>e.kind!=='move'),
      round:b.round||'',level,gold,hp,xp,units:b.units,shop:b.shop,traits:b.traits,items:b.items,
      augments:b.augments,choices:b.choices,lock:r.c.imported?'imported':lock|| (Mains.pinned(r.c)?r.c.compId:''),goal:b.goal,version:db.version,
      smeech:quest?.ids,sequence:quest?.path?.map(t=>[t.add,t.remove]),deployment:play.transfer?[play.transfer.add,play.transfer.remove]:undefined,timing:play.timing,
      recovery:quest?.proof,
      trait_plan:!quest?.recovery&&(quest?.dynamic||synergy?.best)?{goal:quest?.dynamic?'7552':synergy.goal||'',tracked:b.traitFocus==='7552',
        board:synergy?.best?.ids||[]}:undefined,
      lineup:r.c.imported?E.playable(r.c).map(h=>h.heroId):undefined,
      // Seeing the same shop card twice confirms future availability. While the
      // card is still visible the shop/units already supply that evidence.
      readings:Object.values(b.readings).filter(row=>
        !(row.source==='seen'&&(b.shop.includes(row.id)||held.includes(row.id)))&&
        goals.some(t=>t.id===row.id||Season.opposite(db,t.id)===row.id))
        .map(({id,current,total,done,source,stale})=>({id,current,total,done,seen:source==='seen',stale:!!stale})),
      confirmed:b.confirmed,progress:Object.fromEntries(goals.map(t=>[t.id,
        [...new Set([t.label,t.progress,t.next].filter(Boolean))].join(' · ')])),
      candidates:rows.filter(x=>!x.c.imported||x.c===r.c).slice(0,5).map(x=>({id:x.c.imported?'imported':x.c.compId,score:x.score,rivals:Math.round(x.pressure),needs:x.required.length})),
      strategies:play.strategies,tactics:play.memory,adapt:play.adapt,
      transition:review?.ids||[],formation:review?.planned,
      swap:swap&&!swap.id.startsWith('mine-')?swap.id:'',buyable:availableCards.map(h=>h.heroId),
      local:join([primary,lead?.why,tempo.budget,operate,tempo.next,item,swap&&!swap.id.startsWith('mine-')&&('可考虑 '+swap.name+'，'+swap.reason)]),
      field_count:b.pieces.filter(p=>p[1]==null).length,bench_count:b.pieces.filter(p=>p[1]!=null).length,
      unnamed_stars:E.unnamedStars(b),
      pieces:b.pieces.filter(p=>p[0]&&held.includes(p[0])&&p[5]>=82).map(p=>[p[0],p[1]!=null,E.verifiedStar(p,b)])
    };
    // Ignore the clock and movement. Invalidate a spend recommendation if the available budget changes.
    if(b.economy.levelHeld)context.level_held=true;
    const plans=current&&!hasManualInput()&&!context.trait_plan?.goal&&!context.swap&&
      Playbook.planChoices(db,{b,r,play,route,quest,swap});
    if(plans){
      // An untracked, generic trait preview isn't an active unlock.
      // It must neither mask the comparison nor become a swap permission.
      delete context.trait_plan;
      Object.assign(context,{plans,shop_complete:true});
      const reserve=play.tempo.compare.roll?.pairReserve;
      if(reserve)context.timing={...context.timing,pair_reserve:reserve};
    }else if(context.timing.pair_reserve)context.shop_complete=true;
    // Slot numbers are local display evidence only. Moving the bench fill
    // cancels the old action even if the remote list of units is unchanged.
    const signature=Tempo.decisionKey(context,b.funds.checking)+
      (plans?JSON.stringify([play.tempo.compare.fill.slot,Playbook.occupiedCells(b)]):'')+'|'+guideRevision;
    const team=E.playable(r.c).map(h=>h.heroId);
    const reviewKey=Playbook.reviewKey(context,goals,team);
    const reviewSignal=Playbook.reviewSignal(context,goals,team);
    return {b,r,rows,route,recruits,swap,choice,play,quest,synergy,traitReview,primary,economy,operate,competition,item,step,records,picks,context,signature,reviewKey,signal:reviewSignal,review,task,outside};
  }
  function hasEvidence(b){
    return !!(b.units.length||Object.keys(b.traits).length||b.items.length||b.augments.length||
      Object.keys(b.readings).length||b.lock||b.choices.some(Boolean)||b.shop.length);
  }
  function active(){return !!(last&&hasEvidence(last.b));}
  function matchFrame(){
    const f=state?.board;
    return !!(last&&f?.match&&
      (f.round||f.economy?.level||f.units?.length||f.shop?.length||Object.keys(f.traits||{}).length||f.choices?.some(Boolean)));
  }
  function validFrame(){return matchFrame()&&!state.held;}
  function inGame(){return live&&source==='live'&&matchFrame();}
  function select(id,fromCode=false,quiet=false){
    if(mismatch||(!fromCode&&!inGame())||!valid(id))return;
    if(id!=='imported'&&valid(id).archive)return Lineup.useRoster(valid(id),quiet);
    TargetScan.cancel();
    if(id!=='imported')Lineup.release();
    const changed=lock!==id||id==='imported';
    lock=id;
    if(!quiet&&tab!=='live')showTab('live');else render(true);
    if(quiet)Guide.followTarget(id);else Guide.open(id);
    if(changed)Sounds.locked();
    toast('本局阵容 · '+valid(id).name);
  }
  function onBoard(){return !TargetScan.pending&&!dirty&&live&&source==='live'&&validFrame();}
  function realtime(){
    return onBoard()&&!last.awaitingHex&&!last.b.combat&&!last.b.rolling&&!last.b.draft&&
      (!auto.choices?.length||last.b.choices.some(Boolean))&&Date.now()-state.time<=6500;
  }
  function secondsLeft(){
    const read=auto.economy?.timer;
    return Number.isInteger(read)&&read>=0&&read<=90?Math.max(0,read-Math.floor((Date.now()-state.time)/1000)):null;
  }
  function scoutVisible(token){
    if(realtime()&&$('#autoScout').checked&&secondsLeft()>=12&&!hasManualInput())scoutTurns.visible(token);
  }
  function teamCandidate(b,r,rows,quest){
    if(!live||source!=='live'||!state?.board?.match||state.held||dirty||mismatch||TargetScan.pending||
      auto.choices?.length||auto.scout||auto.finished||auto.lineupPage||auto.replay||hasManualInput()||
      Date.now()-state.time>6500||r.offer?.budget)return null;
    return TeamChoice.candidate(db,{...b,observedItems:auto.items||[],observedAugments:signals.observed()},rows,{
      seconds:secondsLeft(),live:true,fixed:Mains.pinned(r.c),quest
    });
  }
  function decideTeam(button,apply){
    const token=Number(button.dataset.token),choice=last?.choice;
    if(!choice||token!==choice.token||button.dataset.id!==choice.id||tab!=='live'||
      !button.isConnected||!button.closest('#matchPanel'))return;
    if(apply&&(button.dataset.do==='switchComp')!==(choice.kind==='switch'))return;
    // The rank, affordability and unlock ledger are live. Rebuild the preview
    // without committing a choice, starting an AI call or moving the roll stop.
    const b=boardNow();
    const rows=onBoard()&&!mismatch?Mains.rank(b,false).rows:[];
    const verified=rows.length&&plan(b,rows,false)?.choice;
    const decision=teamChoices.answer(token,verified);
    if(!decision){
      render(true);toast('局势已变，请核对最新建议');return;
    }
    if(!apply){
      render(true);toast(choice.kind==='switch'?'已保持原阵':'继续自动选阵');return;
    }
    select(decision.id);
  }
  function accept(id){
    return busy&&inflight===id&&cancelled!==id&&config.enabled&&realtime()&&
      lastSent===last?.signature&&(!(last.context.plans||last.context.timing?.pair_reserve)||secondsLeft()>8);
  }
  // Identity, budget and actions only. Never send the player's roster title,
  // API configuration, saved notes, opponent observations or screenshots.
  function hasManualInput(){
    return !!(Object.keys(custom).length||inventory||choices||manual.units.length||excluded.units.length||
      excluded.shop.length||Object.keys(manual.traits).length||Object.keys(excluded.traits).length);
  }
  function diagnosticPlan({b,r,route,play,quest,context,awaitingHex}){
    if(awaitingHex)return;
    const {upgrade,roll,budget,next}=play.tempo;
    const task=quest&&b.tasks['7552'];
    const stars=Object.fromEntries(b.pieces.filter(p=>p[1]==null&&E.verifiedStar(p,b)).map(p=>[p[0],p[2]]));
    const chosen=quest?.path?.length?quest.path:play.transfer?[play.transfer]:[];
    return {round:b.round||'',locked:!!b.lock,lineup:E.playable(r.c).map(u=>u.heroId),carry:route.plan?.lead?.heroId,
      action:play.immediate||'',why:play.adjustment||'',budget:budget||'',next:next||'',strategy:play.strategies||[],
      level:b.economy.level,gold:b.economy.gold,hp:b.economy.hp,target:route.target,levelCost:upgrade?.cost,
      levelAt:upgrade?.threshold,reserve:upgrade?.floor??route.floor,rollId:roll?.id,rollMax:roll?.max,stop:roll?.keep,
      shop:context.buyable,buy:r.offer?.budget?[r.offer.targets[0].heroId]:[],augments:b.augments,
      protection:b.funds.protect,checkingInvestment:b.funds.checking,streak:b.streak,
      compared:route.situation.boards,stronger:route.situation.behind,
      pressure:r.pressure,loss:route.plan?.loss,phase:quest?.phase||'',progress:quest?.value,panel:!!quest?.panel,
      ready:!!quest?.ready,confirm:!!task?.marked,estimated:quest?Season.activeTraits(db,Object.keys(stars),stars).length:undefined,
      goal:quest?.display||[],tenth:quest?.tenth,moves:chosen.map(t=>[t.add,t.remove??null,t.count??null,t.gain||[],t.lose||[]]),
      gear:play.gear.assigned.map(g=>[g.equipId,g.heroId,g.receiver??null,g.mode]),
      manual:hasManualInput(),ai:!!config.enabled};
  }
  function guidesChanged(teams){
    if(!last||!teams.includes(last.r.c)||currentGuide(last.b,last.r)===guideText)return;
    // Rank, shop, session and spending evidence did not change. Revoke
    // obsolete model output locally; new decisions still need a game event.
    update(last.b,last.rows,true);
  }
  function update(b,rows,localOnly=false){
    const text=currentGuide(b,rows[0]);
    if(text!==guideText){guideText=text;guideRevision++;}
    last=plan(b,rows);
    if(last?.awaitingHex){
      cancelPending();clearTimeout(scheduled);
      answer=answerFor=answerChoice=lastSent=lastAiKey=report='';
      reviewProgress=nextReview=settling=rollWindow=boardMark=null;
      reviewedCards.clear();teamChoices.clear();scoutTurns.clear();returnPlan.clear();
      agenda=Tempo.memory();Journal.interrupt();
      updateOverlay();
      if(dialog.open&&$('#coachHome'))$('#coachHome').innerHTML=overview();
      if(onBoard()&&!b.combat&&!b.rolling&&!b.draft)Journal.observe(last);
      if(onBoard()||['clipboard','once','replay'].includes(source)&&validFrame()){
        Timeline.observe(last,source);Timeline.local('核对强化','');
      }else Timeline.idle(live?'hold':source,config.enabled);
      return;
    }
    if(!$('#hudEnabled').checked||hasManualInput())agenda.forgetDisplay();
    if(boardMark&&(!onBoard()||!currentMark()))boardMark=null;
    if(onBoard()&&!b.combat&&!b.rolling&&answer&&answerFor!==last.signature){answer='';answerFor='';}
    if(!localOnly){
      if(last&&onBoard()&&!auto.roundHeld&&!hasManualInput())Journal.track(last,{serial,at:state.time,traits:observedTraits});
      else Journal.interrupt();
    }
    if(last?.context.plans&&answerFor===last.signature&&answer&&realtime()){
      const selected=Playbook.selectPlan(db,last,answerChoice,answer.split('\n')[0]);
      if(selected)last=selected;
      else{answer='';answerFor='';}
    }
    if(last&&onBoard()&&!hasManualInput()){
      const title=answer&&answerFor===last.signature&&realtime()?answer.split('\n')[0]:'';
      const previous=realtime()&&secondsLeft()>8?agenda.lastShown():undefined;
      if(Playbook.samePace(db,last,title))last.outlook=Outlook.build(db,last,previous);
    }
    if(!beforeScout){
      const q=scoutTurns.update(ScoutTurn.proposed(last,{
        enabled:$('#autoScout').checked,live:realtime()&&!mismatch,seconds:secondsLeft(),manual:hasManualInput(),
        returning:scoutTurns.returning,seen:scoutEvidence(),fixed:last&&Mains.pinned(last.r.c),
        priority:auto.choices?.length||auto.scout||auto.finished||auto.lineupPage||auto.replay||auto.roundHeld||
          !!currentMark()||last?.context.plans||last?.context.timing?.pair_reserve
      }));
      const note=q&&ScoutTurn.text(q,heroes);
      if(note)last.scout={...note,token:q.token,id:q.id,alt:q.alt,returned:q.returned};
    }
    updateOverlay();
    if(!onBoard()||b.combat||b.rolling||b.draft||lastSent!==last?.signature)cancelPending();
    if(!last){Timeline.idle(source==='paused'?'paused':'',config.enabled);return;}
    if(dialog.open&&$('#coachHome')){
      const keep=$('.sources')?.open;
      $('#coachHome').innerHTML=overview();
      if(keep&&$('.sources'))$('.sources').open=true;
    }
    const preview=['clipboard','once','replay'].includes(source)&&validFrame();
    if(!onBoard()&&!preview){
      clearTimeout(scheduled);
      if(dirty&&live&&state&&!state.held){Timeline.stale();return;}
      const interrupted=live&&source==='live'&&(!state||state.held||TargetScan.pending);
      if(!interrupted&&source!=='paused'){answer='';answerFor='';if(!busy)lastSent='';}
      Timeline.idle(interrupted?'hold':source,config.enabled);
      return;
    }
    if(onBoard()&&(b.combat||b.rolling)){
      clearTimeout(scheduled);cancelPending();Timeline.stale(b.combat?'战斗中':'商店刷新');return;
    }
    if(onBoard()&&!localOnly){
      if(native&&$('#matchLog').checked&&Number.isInteger(serial)&&!b.draft)send('matchPlan',{serial,plan:diagnosticPlan(last)});
      agenda.observe(last);Journal.observe(last);
    }
    Timeline.observe(last,source);
    if(b.draft){Timeline.local('选秀参考','根据现有装备和目标阵容推算');return;}
    if(source==='replay'){Timeline.local(b.combat?'回放 · 战斗中':'回放预览','');return;}
    if(preview){Timeline.local('本地预览','截图仅在本地分析');return;}
    if(localOnly){
      if(!busy&&!answer)Timeline.local('本地建议','');
      return;
    }
    autoAsk();
  }
  function invoke(payload){
    if(!native)return Promise.reject(Error('请用 Windows 版金铲铲搭子'));
    return native.core.invoke('dispatch',{msg:payload});
  }
  function autoAsk(){
    clearTimeout(scheduled);
    if(!last||last.awaitingHex||!onBoard()||last.b.combat||last.b.rolling||last.b.draft)return;
    Timeline.usage(config,calls,runInfo);
    if(last.quest?.recovery&&(!config.enabled||!markOptions().some(m=>m.kind==='deploy'))){
      Timeline.local('已核对换回位置','');return;
    }
    if(last.b.funds.checking){Timeline.local('核对投资图标','暂缓花钱，下一帧确认');return;}
    const choosing=last.b.choices.some(Boolean);
    if(!choosing&&(last.play.tempo.unclear||last.play.tempo.late)){Timeline.local('本地建议','');return;}
    if(!choosing&&last.play.tempo.compare&&!last.context.plans&&!last.play.equip&&!last.swap){
      Timeline.local('本地建议','');return;
    }
    if(!config.enabled){Timeline.local('本地建议','');return;}
    if(busy)return;
    if(!realtime()){Timeline.local('等待更新','等待下一帧棋盘');return;}
    if(lastSent===last.signature&&answerFor===last.signature&&answer){Timeline.finish(answer,elapsed,responseCalls,recordMark(),responseEffort);return;}
    if(errCount>=3){Timeline.failure('连续失败，已暂停。重新保存 AI 设置可恢复。');return;}
    const {reviewKey,context}=last;
    const newCard=context.buyable.some(id=>!reviewedCards.has(id)&&E.shopCost(context.gold,heroes[id]?.price,last.b.funds));
    const dropped=nextReview?.hp!=null&&context.hp!=null&&nextReview.hp-context.hp>=8;
    if(lastAiKey===reviewKey&&!newCard&&!dropped){
      if(report)Timeline.failure(report);
      else Timeline.local('本地运营','');
      return;
    }
    const timer=secondsLeft();
    if((context.plans||context.timing?.pair_reserve)&&!(timer>8)){Timeline.local('本地建议','');return;}
    if(timer!=null&&timer<5){Timeline.local('本地建议','快开战了，先按本店来牌处理');return;}
    const wait=Playbook.reviewDelay(nextReview,last,newCard,timer,Date.now());
    if(wait>0){
      Timeline.waiting();
      scheduled=setTimeout(autoAsk,wait);return;
    }
    // A two-frame read can change a streak, a selected icon or a shop
    // immediately. Only delay a request already justified by the policy.
    const urgent=context.choices.some(Boolean)||dropped||context.hp!=null&&context.hp<=35;
    if(Number.isInteger(serial)&&!urgent&&(timer==null||timer>5)){
      const now=Date.now(),key=last.signature;
      if(settling?.key!==key)settling={key,since:now};
      const remaining=(newCard?260:580)-(now-settling.since);
      if(remaining>0){Timeline.waiting();scheduled=setTimeout(autoAsk,remaining);return;}
    }
    const marks=markOptions();
    const input={...context,seconds_left:timer};
    input.protected_ids=E.unique([...watch,...[last.traitReview?.carry].filter(Boolean)])
      .filter(id=>last.b.units.includes(id));
    if(marks.length)Object.assign(input,{marks,occupied:Playbook.occupiedCells(last.b),pressure_side:Math.sign(last.play.layout.side)});
    if(new TextEncoder().encode(JSON.stringify(input)).byteLength>16384){
      Timeline.local('本地建议','本轮信息较多，保留本机判断');return;
    }
    askedSerial=serial;askedMarks=JSON.stringify(marks);boardMark=null;
    settling=null;
    if(lastAiKey!==reviewKey)reviewedCards.clear();
    for(const id of context.buyable)if(E.shopCost(context.gold,heroes[id]?.price,last.b.funds))reviewedCards.add(id);
    lastAiKey=reviewKey;
    busy=true;calls++;inflight=++request;lastSent=last.signature;nextReview=null;report='';
    reviewProgress={phase:'正在核对阵容'};Timeline.begin();Timeline.usage(config,calls,'');updateOverlay();
    const id=inflight;
    invoke({type:'ask',profileId:config.profileId,context:input,request:id,auto:true,serial}).catch(error=>{
      if(inflight!==id)return;
      logOutcome(id,'blocked');
      busy=false;inflight=0;lastSent='';
      calls=Math.max(0,calls-1);report=String(error);
      // A connection test can still own the one request slot. Retry on
      // the next live frame, never in a tight dispatch/rejection loop.
      if(report.includes('尚未结束'))lastAiKey='';
      else errCount++;
      updateOverlay();Timeline.failure(report);
    });
  }
  function overview(){
    const {b,r,primary,operate,economy,item,step,competition,records,picks}=last;
    const n=b.pieces.filter(p=>!p[0]).length;
    if(!active())return tip('读盘后显示运营建议。');
    const lockLabel=lock?'取消锁定':'锁定阵容';
    return '<section class="decision"><div class="cRow"><span class="coachLabel" data-do="detail" tabindex="0" data-id="'+r.c.compId+'">'+(lock?'已锁定':'本地匹配')+'　'+esc(r.c.name)+icon('arrow')+'</span>'+act('lock',lockLabel,r.c.compId,'text',lock?'unlock':'lock',null,lockLabel)+'</div><h2>'+esc(primary)+'</h2><p>'+esc(operate)+'</p></section>'+
      (picks.length?advice('强化',picks[0].name+' · '+picks[0].why,'hex'):'')+
      '<div class="advice">'+[['经济',economy,'board'],['过渡',step,'board'],['出装',item,'gear'],['同行',competition,'rivals'],['核对',n?n+' 个弈子外观待确认':'','board']].filter(x=>x[1]).map(([k,t,page])=>advice(k,t,page)).join('')+'</div>'+
      (records.length?'<details class="sources"><summary>本轮策略与资料 · '+records.length+' 条</summary>'+records.map(k=>sourceRow(k)).join('')+'</details>':'');
  }
  function home(){return '<div id="coachHome">'+overview()+'</div>';}
  function board(){
    const b=last.b,e=b.economy;
    sample=(auto.pieces||[]).slice();
    if(!sample[chosenHero]?.preview)chosenHero=-1;
    const copies=E.unique(sample.filter(p=>SeasonRules.fieldCopy(db,p)).map(p=>label(p.name)));
    const pc=sample.map((p,i)=>{
      const where=SeasonRules.fieldCopy(db,p)?'本体待核':(p.slot==null?'场上':'备战 '+(p.slot+1))+(p.star?' · '+p.star+'★':'');
      if(!p.preview)return '<div class="unitCrop" title="弈子重叠，分开后再核对">'+icon('scan')+'<span>'+esc(where)+'</span><b>待核对</b></div>';
      const name=p.name?label(p.name):'待核对';
      return '<div class="unitCrop '+(i===chosenHero?'selected':'')+'"><button data-coach="body" data-id="'+i+'" aria-label="核对 '+esc(where+' · '+name)+'"><canvas width="40" height="48" data-crop="'+i+'"></canvas></button><span>'+esc(where)+'</span><b>'+esc(name)+'</b></div>';
    }).join('');
    const unknown=sample.filter(p=>!p.name).length;
    return '<div class="cRow sectionTitle"><b>局势读数</b><small>'+esc(b.round?'回合 '+b.round:'')+(e.xp?'　经验 '+e.xp.join('/'):'')+(e.timer!=null?'　剩余 '+e.timer+' 秒':'')+'</small>'+act('restore','恢复自动','','text')+'</div>'+
      '<div class="cRow editNumbers">'+[['level','等级',1,11],['gold','金币',0,999],['hp','血量',0,100]].map(([key,name,min,max])=>'<label>'+name+'<input type="number" min="'+min+'" max="'+max+'" placeholder="'+(auto.economy?.[key]??'未知')+'" id="number-'+key+'" value="'+(custom[key]??'')+'"></label>').join('')+
      '<label title="连胜填正数，连败填负数，留空自动读取。只影响本回合">连胜 / 连败<input type="number" min="-30" max="30" id="number-streak" placeholder="'+esc(Tempo.streakLabel(b.streak)||'胜正败负')+'" value="'+(b.streakManual?b.streak:'')+'"></label>'+act('applyNumbers','应用','','primary')+'</div>'+
      tip('留空跟随识别。')+
      '<div class="cRow sectionTitle"><b>场上 '+sample.filter(p=>p.slot==null).length+'　备战席 '+sample.filter(p=>p.slot!=null).length+'</b><small>'+unknown+' 个待核对</small>'+act('manual','编辑持有','','text')+'</div>'+
      (copies.length?tip(copies.join('、')+'有可移动的复制体。场上只记录持有，无法区分本体时不提示合星或换位。'):'')+
      (pc?'<div class="unitCrops">'+pc+'</div>':tip('尚未识别到备战血条。'))+
      (sample[chosenHero]?'<div class="cRow calibration"><strong>对应弈子</strong><input id="bodyName" list="heroNames" placeholder="输入英雄名" autocomplete="off"><datalist id="heroNames">'+db.heroes.map(h=>'<option value="'+esc(h.name)+'">'+esc(h.price+' 费 · '+h.traits.join(' / '))+'</option>').join('')+'</datalist>'+act('learn','确认并记住','','primary')+'</div>':'')+
      '<div class="cRow sectionTitle"><b>外观校准</b><small>'+esc(auto.vision||'MobileNetV3')+' · 本季已存 '+(totalLearned??auto.learned??0)+' 份</small></div>'+
      tip('本轮推测 '+(auto.inferred||0)+' 份，手动确认后保存。')+
      '<div class="cRow sectionTitle"><b>已持有</b><small>'+esc(unitList(b.units)||'待识别')+'</small></div>'+
      '<div class="cRow sectionTitle"><b>商店</b><small>'+esc(unitList(b.shop)||'待识别')+'</small></div>';
  }
  function paint(){
    $$('canvas[data-crop]').forEach(canvas=>drawPiece(canvas,sample[+canvas.dataset.crop]));
  }
  function drawPiece(canvas,p){
    if(!p?.preview)return;
    const pixels=atob(p.preview);
    if(pixels.length!==40*48*3)return;
    const ctx=canvas.getContext('2d'),img=ctx.createImageData(40,48);
    for(let i=0,j=0;i<pixels.length;i+=3,j+=4){
      for(let k=0;k<3;k++)img.data[j+k]=pixels.charCodeAt(i+k);
      img.data[j+3]=255;
    }
    ctx.putImageData(img,0,0);
  }
  function gear(){
    const {b,r}=last,groups=E.unique(db.items.map(p=>p.type||'装备'));
    if(!groups.includes(category))category=groups[0];
    const owned=b.items.map((k,i)=>itemAction('dropGear',i,k,'移除 '+pickName(k),'chip picked')).join('');
    const craftable=db.items.filter(i=>i.synthesis1&&i.synthesis1!=='0'&&b.items.includes(i.synthesis1)&&
      b.items.filter(k=>k===i.synthesis2).length>Number(i.synthesis1===i.synthesis2));
    const matches=last.play.gear.matches.slice(0,6);
    return '<div class="cRow sectionTitle"><b>我的装备</b><small>'+(inventory?'手动':'画面识别')+' · '+b.items.length+' 件</small>'+act('autoGear','恢复自动','','text')+act('clearGear','清空装备','','text')+'</div>'+
      '<div class="chipwrap">'+(owned||tip('可重复添加散件。'))+'</div>'+
      '<div class="cRow sectionTitle"><b>'+(active()?esc(r.c.name)+' · ':'')+'出装建议</b></div>'+
      (matches.length?'<div class="gearResult">'+matches.map(g=>'<div>'+image('i',g.equipId)+'<div><b>'+esc(pickName(g.equipId))+'</b> → '+(g.temp?esc(label(g.temp))+'代拿 → ':'')+esc(label(g.heroId))+'<small>'+esc(g.type==='craft'?'可合 · '+g.recipe.map(pickName).join(' + '):g.type==='owned'?'已有成装':'还差 '+pickName(g.need))+'</small></div></div>').join('')+'</div>':tip('暂无匹配装备。'))+
      (craftable.length?'<div class="cRow sectionTitle"><b>当前能合</b></div><div class="chipwrap">'+craftable.map(i=>itemAction('combine',i.id,i.id,'合成 '+i.name+' · '+pickName(i.synthesis1)+' + '+pickName(i.synthesis2),'chip')).join('')+'</div>':'')+
      '<div class="quick categories">'+groups.map(g=>act('category',g,g,'filter '+(g===category?'active':''),categories[g]||'layers',null,groupNames[g]||g)).join('')+'</div>'+
      '<div class="itemGrid">'+db.items.filter(i=>(i.type||'装备')===category).map(i=>{
        const recipe=i.synthesis1!=='0'&&i.synthesis1?[pickName(i.synthesis1),pickName(i.synthesis2)].join(' + '):'';
        const description=['添加 '+i.name,recipe,i.basicDesc,i.descText].filter(Boolean).join('\n');
        return itemAction('addGear',i.id,i.id,description,'gearBtn');
      }).join('')+'</div>';
  }
  function hex(){
    const {b,picks,r,awaitingHex}=last;
    const lead=picks[0],close=lead&&picks[1]&&lead.score-picks[1].score<6;
    const title=awaitingHex?.title||(!lead?'等待三选一画面':!lead.score?'没有明显偏好':(close?'分数接近，倾向':'建议拿')+'第 '+(lead.i+1)+' 项 · '+lead.name);
    return '<div class="decision"><span class="coachLabel">'+(active()?esc(r.c.name)+' · ':'')+'本地评估</span><h2>'+esc(title)+'</h2>'+
      '<p>'+esc(awaitingHex?.detail||(picks.length>1?'如有刷新次数，可先看第 '+(picks.at(-1).i+1)+' 格。依据阵容、血量、经济与装备估算。':'在完整游戏画面中自动读取，也可以手动填写。'))+'</p></div>'+
      (awaitingHex?confirmRequired(awaitingHex)+(choices?act('autoHex','恢复自动'):''):
      '<div class="hexOptions">'+[0,1,2].map(i=>{
        const a=picks.find(h=>h.i===i),isTop=lead&&a===lead&&lead.score,chosen=a&&augments.includes(a.id);
        return '<section class="'+(isTop?'favorite':'')+'"><div class="cRow"><b>第 '+(i+1)+' 项</b><small>'+(isTop?'优先':'')+'</small></div>'+
          '<input list="hexNames" id="hex'+i+'" placeholder="搜索强化" value="'+esc(a?.name||'')+'">'+(a?'<em>'+esc(a.why)+'</em><p>'+esc(a.desc)+'</p>'+act('take',chosen?'已选':'记为已选 · '+a.name,a.id,chosen?'primary':'outline','check',null,chosen?'已选':'记为已选'):'')+'</section>';
      }).join('')+'</div>'+
      '<div class="cRow">'+act('rate','重新评估','','primary')+act('autoHex','恢复自动')+act('clearHex','清空候选','','text')+'</div>')+
      '<datalist id="hexNames">'+Object.entries(db.hex).map(([id,n])=>'<option value="'+esc(n)+'"></option>').join('')+'</datalist>'+
      '<div class="cRow sectionTitle"><b>本局已选</b><input id="chosenHex" list="hexNames" placeholder="补记已选强化" aria-label="补记已选强化">'+act('addHex','添加本局已选','','primary')+'</div>'+
      '<div class="chipwrap">'+(augments.map(id=>'<span class="chip picked">'+esc(db.hex[id])+act('dropHex','移除 '+db.hex[id],id,'text')+'</span>').join('')||
        (b.uncertainHex.length?'':tip('还没读到已选强化，可直接按名称补记。')))+'</div>'+
      b.uncertainHex.map(group=>'<div class="cRow chipwrap"><small>共用图标，核对档位</small>'+group.map(id=>'<span class="chip">'+esc(db.hex[id])+act('take','确认 '+db.hex[id],id,'text')+'</span>').join('')+act('dropHex','忽略这组图标',group[0],'text')+'</div>').join('')+
      (b.funds.protect?tip(b.funds.name+' · 未满 '+b.funds.protect+' 金先不花，攒够后只用超出的部分。'):b.funds.cap>50?tip('当前利息上限按 '+b.funds.cap+' 金计算。'):'');
  }
  function rivalsPage(){
    const target=last.r.c;
    const when=x=>{
      if(!x.inferred)return '';
      const age=E.age(auto.round,x.observed);
      if(!Number.isFinite(age))return ' · 回合待核对';
      return ' · '+x.observed+(age>=7?' · 已过期':age>=4?' · 仅供参考':'');
    };
    return '<div class="decision"><span class="coachLabel">'+(active()?esc(target.name)+' · ':'')+'已记录 '+rivals.filter(Boolean).length+' / 7 家</span>'+
      '<h2>'+last.r.contested.length+' 家可能同行</h2><p>'+esc(last.competition)+'</p></div>'+
      ($('#autoScout').checked&&inGame()&&!scoutTurns.muted?
        act('muteScouting','本局不再提醒侦察','','text','moon'):'')+
      '<div class="cRow sectionTitle"><b>选择对手位置</b>'+act('pause','先暂停己方识别','','text')+'</div>'+
      '<div class="quick rivals">'+rivals.map((x,i)=>act('rivalSlot',(i+1)+' 号'+(x?' · 已记录':''),i,'filter '+(i===slot?'active':''),x?'personOK':'person',i+1)).join('')+'</div>'+
      '<div class="cRow"><select id="rivalComp" aria-label="对手阵容">'+Actions.selectLabel+db.comps.map(c=>'<option value="'+c.compId+'" '+(c.compId===(rivals[slot]?.id||target.compId)?'selected':'')+'>'+esc(c.name)+'</option>').join('')+'</select>'+act('saveRival','记录阵容','','primary')+act('scout','3 秒后读对手')+act('scoutPaste','粘贴对手截图')+'</div>'+
      tip(scout?'即将读取对手画面，请切到游戏里对应的棋盘。':'切到对方棋盘前先暂停识别。重复记录会覆盖原位置。')+
      (scout?act('cancelScout','取消本次读取'):'')+
      '<div class="opponents">'+rivals.map((x,i)=>x?'<div class="cRow"><b>'+(i+1)+' 号</b><span>'+esc(valid(x.id)?.name||'暂不能确定')+'</span><small>'+esc(x.method+when(x)+' '+unitList(x.units.slice(0,4)))+'</small>'+act('dropRival','移除',i,'text')+'</div>':'').join('')+'</div>'+
      (rivals.some(Boolean)&&recentSightings()?tip(recentSightings()):rivals.some(Boolean)||recentSightings()?'':tip('暂无记录。'));
  }
  let lookupRequest=0,lookupLibrary=null;
  function clearLookup(){
    clearTimeout(lookupTimer);lookupRequest++;
    lookupLibrary=null;
    $('#lookup').value='';
    $('#lookupHits').replaceChildren();
  }
  function sectionRows(rows){return rows.map(k=>sourceRow(k,true)).join('');}
  function showSections(rows,searching=false){
    $('#lookupHits').innerHTML=SeasonBook.groups(rows,searching?null:book.counts||{}).map(s=>
      '<details class="sources '+s.style+'" data-section="'+esc(s.kind)+'" data-count="'+s.count+'"'+(searching?' open':'')+'>'+
        '<summary>'+esc(s.name)+'<span>'+num(s.count)+' '+s.unit+'</span></summary>'+
        '<div class="sectionRows">'+sectionRows(s.items)+'</div></details>'
    ).join('')||tip(searching?'没有找到相关资料':'暂时没有本赛季的资料，请先同步数据。');
  }
  function showKnowledge(preserve=false){
    $('#bookCount').textContent=num(book.count)+' 条资料';
    $('#bookVersion').textContent=book.version&&db?'S'+db.set+' · '+book.version:'本赛季';
    const query=$('#lookup').value.trim();
    clearTimeout(lookupTimer);lookupRequest++;
    if(query&&db){send('lookup',{query,request:lookupRequest});return;}
    const previous=preserve&&lookupLibrary===db?$$('#lookupHits details[data-section]'):[];
    lookupLibrary=db;
    const top=previous.length?$('.settingsBody').scrollTop:0;
    showSections(book.entries);
    if(previous.length){
      // The guide group loads from the new index. Keep other lazy sections
      // (including later pages) when the season and group size still match.
      for(const el of $$('#lookupHits details[data-section]')){
        const old=previous.find(s=>s.dataset.section===el.dataset.section);
        if(!old)continue;
        const rows=el.querySelector('.sectionRows');
        const oldRows=old.querySelector('.sectionRows');
        if(el.dataset.section===SeasonBook.guideSource&&old.open&&oldRows.childElementCount){
          el.dataset.restoreCount=Math.min(oldRows.childElementCount,Number(el.dataset.count));
          el.dataset.restoreTop=top;
        }else if(el.dataset.section!==SeasonBook.guideSource&&old.dataset.count===el.dataset.count&&
          !rows.childElementCount&&!old.dataset.loading){
          rows.replaceWith(oldRows);
          const more=old.querySelector('.sectionMore');
          if(more)el.append(more);
        }
        el.open=old.open;
      }
      $('.settingsBody').scrollTop=top;
    }
  }
  function refreshKnowledge(data){
    if(!db||data?.version!==db.version||!Array.isArray(data.entries))return;
    const previous=book;
    book=data;
    // The summary can arrive just before the matching diagram. It contains
    // reference material only, never a reason to select a roster or ask AI.
    if(last&&!last.awaitingHex){
      last.records=knowledgeRecords(last.b,last.r,last.play);
      if(dialog.open&&$('#coachHome')){
        const keep=$('#coachHome .sources')?.open;
        $('#coachHome').innerHTML=overview();
        if(keep&&$('#coachHome .sources'))$('#coachHome .sources').open=true;
      }
    }
    if(!Settings.visible?.()||$('#aiPane').hidden)return;
    if(!$('#sourceBook').hidden)showKnowledge(true);
    else if(!$('#guideBook').hidden){
      const builtins=list=>JSON.stringify(list.filter(k=>k.source==='运营参考'));
      if(builtins(previous.entries)!==builtins(book.entries))Notebook.paint();
    }
  }
  function loadSection(section){
    if(section.dataset.loading||$('#lookup').value.trim()||!db)return;
    const offset=section.querySelector('.sectionRows').childElementCount;
    if(offset>=Number(section.dataset.count))return;
    section.dataset.loading='1';
    const more=section.querySelector('.sectionMore');if(more)more.disabled=true;
    send('lookup',{source:section.dataset.section,offset,request:lookupRequest});
  }
  function appendSection(data){
    const section=Array.from($('#lookupHits').children).find(el=>el.dataset.section===data.source);
    if(!section?.dataset.loading)return;
    delete section.dataset.loading;
    const list=section.querySelector('.sectionRows');
    if(list.childElementCount!==data.offset||data.rows.some(row=>row.source!==data.source))return;
    section.querySelector('.sectionMore')?.remove();
    list.insertAdjacentHTML('beforeend',sectionRows(data.rows));
    if(section.dataset.restoreCount){
      if(section.open&&data.rows.length&&list.childElementCount<Number(section.dataset.restoreCount)){
        loadSection(section);
        return;
      }
      if(section.open)$('.settingsBody').scrollTop=Number(section.dataset.restoreTop);
      delete section.dataset.restoreCount;
      delete section.dataset.restoreTop;
    }
    if(data.rows.length&&list.childElementCount<Number(section.dataset.count)){
      section.insertAdjacentHTML('beforeend','<button type="button" class="text sectionMore" data-more>查看更多</button>');
    }
  }
  document.addEventListener('toggle',e=>{
    const el=e.target;
    if(el.open&&el.matches('#lookupHits details[data-section]')&&!el.querySelector('.sourceRow'))loadSection(el);
  },true);
  function open(key){
    if(!last||!db)return;
    const views={overview:home,board,gear,hex,rivals:rivalsPage};
    ui=key;
    const root='<div class="popupTitle"><h2>'+icon('grid')+' '+pageNames[key]+'</h2>'+closeBtn+'</div>'+
      '<div class="coachTabs">'+Object.entries(pageNames).map(([k,n])=>act(k,n,'',k===key?'current':'',glyphs[k],null,n)).join('')+'</div>';
    showModal(root+'<div class="coachPane" data-page="'+key+'">'+views[key]()+'</div>');
    paint();
  }
  function redraw(key=ui){
    render(true);if(dialog.open&&$('.coachPane'))open(key);
  }
  function receive(type,data){
    if(type==='markShown'){
      if(data?.serial===serial&&data.request===markRequest&&lastShown!==markRequest&&boardMark){
        const m=currentMark();
        if(m&&Playbook.checkedMark(db,last,data.mark,[m])&&Object.keys(m).every(k=>data.mark[k]===m[k])){
          lastShown=markRequest;
          shownCount++;
          Timeline.markShown(markRequest);
          markState(overlayPlan());
        }
      }
      return true;
    }
    if(type==='scoutShown'){
      if(data?.serial===serial&&last?.b.round===data.round&&$('#hudEnabled').checked)scoutVisible(data.token);
      return true;
    }
    if(type==='decisionShown'){
      if(last&&onBoard()&&data?.serial===serial&&last.b.round===data.round){
        if(realtime()&&$('#hudEnabled').checked&&!hasManualInput()&&secondsLeft()>8)agenda.displayed(data);
        if(data.token===Journal.token())Journal.shown(data);
      }
      return true;
    }
    if(type==='shopDirty'){clearSight();scoutTurns.clear();scoutCells.clear();}
    if(type==='suspended'||type==='error'||type==='live'||type==='frame'&&data?.frame?.lineupPage){
      clearSight();
      teamChoices.clear();
      scoutTurns.clear();scoutCells.clear();
      agenda.forgetDisplay();
      signals.interrupt();settling=null;
    }
    if(type==='shopDirty'||type==='suspended'){
      teamChoices.clear();
      Journal.interrupt();
      boardMark=null;askedMarks='';dirty=true;clearTimeout(scheduled);cancelPending();
      if(type==='shopDirty'&&live){
        $('#matchPanel')?.classList.add('refreshing');
        Timeline.stale();
      }
      return type==='shopDirty';
    }
    if(type==='live'&&data){
      dirty=false;
      if(source==='once'||source==='clipboard'){taskLog.clear();confirmed.clear();}
      clearTimeout(scoutTimer);scout=0;scoutRequest++;
      return false;
    }
    if(type==='library'){
      if(db&&db.set!==data.set){totalLearned=null;book={entries:[],count:0};}
      if(book.version!==data.version)book={entries:[],count:0};
      return false;
    }
    if(type==='knowledge'){
      refreshKnowledge(data);
    }else if(type==='results'){
      if(!$('#sourceBook').hidden&&db?.version===data.version&&lookupRequest===data.request&&$('#lookup')?.value.trim()===data.query){
        if(data.query)showSections(data.rows,true);
        else appendSection(data);
      }
    }else if(type==='rival'){
      if(!scout||data.request!==scoutRequest)return true;
      const idx=scout-1;scout=0;
      if(data.error){toast(data.error);redraw('rivals');return true;}
      if(!data.units.length&&!Object.keys(data.traits).length){toast('对手画面缺少弈子或羁绊，请手动记录');redraw('rivals');return true;}
      const out=E.rank(db,{...data,shop:[]})[0];
      if(!out?.matched.length&&!out?.overlap.length){toast('缺少可靠线索');redraw('rivals');return true;}
      // A pasted board can be from another game. A player-selected slot is
      // not evidence that this is a current live board with a known round.
      const round=!data.fromPaste&&data.round;
      const evidence=round&&Playbook.scout(db,data,round);
      rivals[idx]={...evidence,id:out.c.compId,observed:round||'',inferred:true,
        method:(data.fromPaste?'截图':'侦察')+'推测 · 待核对',units:data.units};
      redraw('rivals');toast('已记录 '+(idx+1)+' 号对手');
    }else if(type==='learned'){
      totalLearned=data;Settings.resetConfirmation();redraw('board');toast(data?'已保存本季外观特征':'已清除校准');
    }else if(type==='coachModels'){
      AIProfiles.models(data);
    }else if(type==='coachConfig'){
      clearTimeout(scheduled);nextReview=null;
      boardMark=null;cancelPending();config=data;answer='';answerFor='';lastSent='';lastAiKey='';reviewedCards.clear();report='';errCount=0;runInfo='';
      if(data.change)Studio.library();
      Timeline.invalidate();
      if(db)render(true);
      AIProfiles.load(data);
    }else if(type==='coachProgress'){
      if(accept(data.request)){
        Timeline.update(data);
        const progress=Playbook.reviewProgress(db,last,data);
        if(progress){reviewProgress=progress;updateOverlay();}
      }
    }else if(type==='coachReply'){
      if(data.test){AIProfiles.reply(data);return true;}
      if(!busy||inflight!==data.request)return true;
      const action=data.review?.action;
      const heading=data.text?.split('\n')[0];
      const selected=last?.context.plans&&!data.error&&accept(data.request)&&
        Playbook.selectPlan(db,last,action,heading);
      const fresh=accept(data.request)&&(!last.context.plans||data.error||selected);
      logOutcome(data.request,!fresh?'stale':data.error?'rejected':'accepted');
      busy=false;inflight=0;reviewProgress=null;
      calls=Math.max(0,calls+(data.calls??1)-1);
      if(!fresh){
        lastSent='';report='';
        if(cancelled===data.request){
          // The canceling board/guide update has already withdrawn this
          // message. Re-enter only the scheduler, never reset the shelf.
          if(db)autoAsk();
          return true;
        }
      }else if(data.error){
        errCount++;report=data.error;lastSent='';
      }else{
        errCount=0;report='';answer=data.text;answerFor=lastSent;elapsed=data.ms;responseCalls=data.calls;
        answerChoice=selected?data.review.action:'';
        agenda.approved(data.review?.action);
        nextReview=Playbook.reviewSchedule(last,data.review,Date.now());
        const kind=data.mark?.kind,action=kind==='shop'?'buy':kind==='deploy'?'deploy':kind==='augment'?'augment':'hold';
        const tool=kind==='shop'?'mark_shop':kind==='augment'?'mark_augment':kind==='bench'?'mark_bench':'mark_board';
        boardMark=kind&&data.review?.action===action&&['model','linked'].includes(data.review.marker)&&
          data.tools?.includes(tool)?data.mark:null;
        markRequest=boardMark?data.request:0;
        const checked=selected?selected.play.tempo.roll:Playbook.checkedRoll(db,last.b,last.play.tempo.roll,heading);
        const window=selected?.play.tempo.window||rollWindow;
        if(checked&&window&&(!rollWindow||rollWindow.key!==window.key||checked.keep>rollWindow.keep)){
          // This exact reply can shorten the burst. Rebind only to this
          // synchronous recomputation, never to an incoming shop or frame.
          rollWindow={...window,keep:checked.keep};
          answerFor=lastSent=plan({...last.b},last.rows,false).signature;
        }
        const used=E.unique(data.tools||[]).map(t=>tools[t]).filter(Boolean);
        responseEffort=Tempo.reasoningLabel(data.reasoningSent,data.reasoningFallback);
        runInfo=[data.managed?'Rig · 兼容模式':'Rig · 本地读盘',responseEffort,used.join('、')].filter(Boolean).join(' · ');
      }
      if(db)render(true);
    }else return false;
    return true;
  }
  document.addEventListener('input',ev=>{
    if(ev.target.id!=='lookup')return;
    const query=ev.target.value.trim();
    clearTimeout(lookupTimer);
    if(!query){showKnowledge();return;}
    const request=++lookupRequest;
    lookupTimer=setTimeout(()=>send('lookup',{query,request}),140);
  });
  document.addEventListener('click',async ev=>{
    const more=ev.target.closest('#lookupHits [data-more]');
    if(more)return loadSection(more.closest('details'));
    const el=ev.target.closest('[data-coach]');if(!el||el.disabled)return;
    if(!db&&!el.closest('#aiForm'))return;
    const k=el.dataset.coach,id=el.dataset.id||'';
    if(k in pageNames){

      chosenHero=-1;open(k);return;
    }
    const b=last?.b;
    const confirm=label=>{
      if(el.dataset.yes)return true;
      el.dataset.yes='1';
      Actions.set(el,'check','再次点击'+label,k==='forget'?'确认清除':'确认删除');
      Actions.hint(el,true);
      setTimeout(()=>{if(el.isConnected&&el.dataset.yes)Settings.resetConfirmation();},4000);
      return false;
    };
    try{
      switch(k){
        case 'trackTrait':{
          if(!inGame()||!onBoard()||last.quest||!Synergy.rule(b.tasks[id])||b.tasks[id].special)return;
          const selected=traitFocus===id;
          if(!selected&&!last.synergy?.others?.some(p=>p.goal===id)&&!last.synergy?.nearby?.some(p=>p.goal===id))return;
          traitFocus=selected?'':id;
          render(true);
          toast(selected?'已恢复按阵容推算':'本局追踪'+heroes[id].name+'，保留当前阵容');
          break;
        }
        case 'trackSmeech':{
          if(!inGame()||!b.tasks['7552']?.special||b.tasks['7552'].ready)return;
          traitFocus=traitFocus==='7552'?'':'7552';
          if(!traitFocus)returnPlan.clear();
          render(true);
          toast(traitFocus?'本局优先算史密奇，保留当前阵容':'已恢复按阵容推算');
          break;
        }
        case 'dismissTask':{
          if(!b?.readings[id])return;
          taskLog.dismiss(id);
          render();
          if(dialog.open&&el.closest('.heroProfile'))Guide.hero(id);
          break;
        }
        case 'mission':{
          if(!b?.tasks[id]||db.set!==19)return;
          if(confirmed.has(id))confirmed.delete(id);
          else{
            if(b.tasks[id].blocked)return;
            confirmed.add(id);
          }
          render();
          if(dialog.open&&el.closest('.heroProfile'))Guide.hero(id);
          break;
        }
        case 'lock':
          if(lock!==id&&(mismatch||!valid(id)))return;
          TargetScan.cancel();
          if(id!=='imported'&&valid(id)?.archive){Lineup.useRoster(valid(id));break;}
          if(lock!==id&&inGame()){select(id);break;}
          lock=lock===id?'':id;
          if(lock!=='imported')Lineup.release();
          if(el.closest('#guide')){
            render(true);
            if(!lock&&inGame()&&tab==='live')Guide.open(last.r.c.compId,last.b,true);
          }else redraw();
          if(lock)Sounds.locked();
          else{Sounds.stopSalute();Sounds.play('release');}
          toast(lock?'已锁定 '+valid(id).name:'已取消锁定');break;
        case 'manual':closeModal();pick('hero');break;
        case 'restore':custom={};signals.setStreak();redraw();break;
        case 'applyNumbers':{
          const next={};for(const key of ['gold','level','hp']){
            const box=$('#number-'+key);
            if(!box.checkValidity()){box.reportValidity();return;}
            if(box.value!=='')next[key]=+box.value;
          }
          const streak=$('#number-streak');
          if(!streak.checkValidity()){streak.reportValidity();return;}
          signals.setStreak(auto.round,streak.value===''?null:+streak.value);
          custom=next;redraw();break;
        }
        case 'inspectCrop':{
          if(!auto.pieces?.[+id]?.preview)return;
          chosenHero=+id;open('board');$('#bodyName')?.focus();break;
        }
        case 'body':{
          // Keep the crop that was clicked even if a new live frame arrives.
          const selected=sample[+id],all=sample;
          if(!selected?.preview)return;
          chosenHero=+id;
          const current=auto.pieces;
          auto.pieces=all;open('board');auto.pieces=current;
          if(selected.name)$('#bodyName').value=heroes[selected.name]?.name||'';
          $('#bodyName')?.focus();break;
        }
        case 'learn':{
          const p=sample[chosenHero];
          if(!p?.preview)return;
          const name=$('#bodyName').value.trim();
          const hero=db.heroes.find(h=>h.name===name||short(h.name)===name||h.aliases?.includes(name));
          if(!hero){toast('请从列表里选择英雄');return;}
          if(p.name&&p.name!==hero.id)excluded.units=E.unique([...excluded.units,p.name]);
          if(!manual.units.includes(hero.id))manual.units.push(hero.id);
          excluded.units=excluded.units.filter(v=>v!==hero.id);
          p.name=hero.id;chosenHero=-1;
          render(true);
          await invoke({type:'learn',set:db.set,id:hero.id,feature:p.feature,preview:p.preview});break;
        }
        case 'forget':if(confirm('确认清除本季样本')){Settings.resetConfirmation();await invoke({type:'forget'});}break;
        case 'autoGear':inventory=null;redraw();break;
        case 'clearGear':inventory=[];redraw();break;
        case 'addGear':if(b.items.length>=18){toast('已添加 18 件装备');break;}inventory=[...b.items,id];redraw();break;
        case 'dropGear':inventory=b.items.slice();inventory.splice(+id,1);redraw();break;
        case 'category':category=id;open('gear');break;
        case 'combine':{
          const item=items[id],remaining=b.items.slice();
          for(const part of [item.synthesis1,item.synthesis2]){const i=remaining.indexOf(part);if(i<0)return;remaining.splice(i,1);}
          inventory=[...remaining,id];redraw();break;
        }
        case 'rate':{
          const c=[0,1,2].map(i=>$('#hex'+i).value.trim());
          const ids=c.map(n=>Object.keys(db.hex).find(k=>db.hex[k]===n)||'');
          if(ids.some((v,i)=>!v&&c[i])){toast('未找到强化名称，请从列表中选择');return;}
          if(E.unique(ids.filter(Boolean)).length!==ids.filter(Boolean).length){toast('三个候选请分别选择');return;}
          choices=ids;redraw();break;
        }
        case 'clearHex':choices=[];redraw();break;
        case 'autoHex':choices=null;redraw();break;
        case 'addHex':{
          const name=$('#chosenHex').value.trim();
          const ids=Object.keys(db.hex).filter(key=>db.hex[key]===name);
          if(ids.length!==1){toast('请从列表里选择完整的强化名称');return;}
          signals.choose(ids[0]);augments=signals.values(auto.round).augments;redraw();break;
        }
        case 'take':
          if(!db.hex[id]||!el.isConnected||!last)return;
          if(el.dataset.required){
            const current=waitingForHex(b,last.r);
            if(!current?.slot||current.id!==id||current.panelKey!==el.dataset.required||current.panelKey!==last.awaitingHex?.panelKey)return;
          }else if(!b.uncertainHex.some(group=>group.includes(id))&&
            (last.awaitingHex||!last.picks.some(p=>p.id===id)))return;
          signals.choose(id);augments=signals.values(auto.round).augments;
          // Resolving a shared icon on the board is not a manual override of
          // the candidate panel. A stale empty override would mute all marks.
          if(b.choices.some(Boolean))choices=[];
          redraw();break;
        case 'dropHex':signals.remove(id);augments=signals.values(auto.round).augments;redraw();break;

        case 'dismissScout':case 'muteScout':
          if(!el.isConnected||!el.closest('#matchPanel')||!scoutTurns.dismiss(+id,k==='muteScout'))return;
          render(true);
          break;
        case 'muteScouting':
          scoutTurns.mute();
          render(true);open('rivals');
          toast('本局不再提醒侦察');
          break;
        case 'rivalSlot':slot=+id;open('rivals');break;
        case 'saveRival':rivals[slot]={id:$('#rivalComp').value,units:[],method:'手动记录'};redraw();break;
        case 'dropRival':rivals[+id]=null;redraw();break;
        case 'scout':case 'scoutPaste':{
          if(scout)return;
          const request=++scoutRequest;
          scout=slot+1;
          if(live)try{await invoke({type:'stop'});}catch(e){
            if(request===scoutRequest){scout=0;toast(String(e));}
            break;
          }
          if(request!==scoutRequest)break;
          open('rivals');
          scoutTimer=setTimeout(()=>{invoke({type:'scout',request,paste:k==='scoutPaste'}).catch(e=>{
            if(request===scoutRequest){scout=0;toast(String(e));}
          });},k==='scout'?3000:0);
          break;
        }
        case 'cancelScout':clearTimeout(scoutTimer);scoutRequest++;scout=0;open('rivals');break;
        case 'ref':send('reference',{url:id});break;
        default:if(el.closest('#aiForm'))AIProfiles.handle(k,confirm);
      }
    }catch(error){toast(String(error));}
  });
  return {matchReady:validFrame,profile:()=>({id:config.profileId,model:config.model}),
    posterProfile:()=>({profileId:config.profileId,name:config.name,base:config.base,model:config.model}),
    markState,confirmRequired,decideTeam,choiceVisible:teamChoices.visible,scoutVisible,scoutEvidence,diagnosticPlan,overlayPlan,currentMark,inGame,scouted,refreshing:()=>dirty&&!state?.held,current:()=>last,select,watching,toggleWatch,traitChoices,drawPiece,
    guides:()=>book.entries.filter(k=>k.source==='运营参考'),guidesChanged,sourceLink,showKnowledge,clearLookup,clearIntel,merge,update,receive,overlay,advance,reset,tick:autoAsk,newGame:Timeline.newGame,hasSession:Timeline.hasSession};
})();

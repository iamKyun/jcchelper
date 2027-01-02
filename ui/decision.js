'use strict';
// One opportunity per match, with independent observations. No board, prompt,
// request ID, player name, raw OCR or local strategy is retained in the recap.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const P=typeof module==='object'?require('./playbook'):root.Playbook;
  const Strategy=typeof module==='object'?require('./strategy'):root.Strategy;
  const Tempo=typeof module==='object'?require('./tempo'):root.Tempo;
  const integer=(n,a,b)=>Number.isInteger(n)&&n>=a&&n<=b;
  const modes={safe:'保前四',balance:'均衡',win:'冲第一'};
  const actions={hold:'先留钱',roll:'先搜牌',level:'先升级'};
  let seed=0;

  const label=s=>typeof s==='string'&&s.length>0&&s.length<=18&&/^[\p{L}\p{N} ·&/＋+.'’\-]+$/u.test(s)&&s.trim()===s;
  const validId=id=>typeof id==='string'&&/^[a-zA-Z0-9_-]{1,32}$/.test(id);

  // Both goals share the same verified board, timing and stop line. Never
  // call the planner twice, advance a roll window or retain the live options.
  function compareGoals(plan,db,d){
    const {b,play,route,context}=plan,{economy:e}=b;
    const danger=route?.situation?.danger;
    if(typeof danger!=='boolean'||b.previewOnly||b.roundHeld||b.shopComplete!==true||
      !Tempo.turn(d.round)||!integer(e.hp,1,100)||!play.timing||!b.funds||
      context&&!context.plans||!P.planChoices(db,plan))return;
    const {options,roll:trial,window}=play.tempo.compare;
    if(options.length!==3||new Set(options.map(o=>o.key)).size!==3)return;
    const hold=options.find(o=>o.key==='hold'),roll=options.find(o=>o.key==='roll'),up=options.find(o=>o.key==='level');
    const safe=Strategy.choosePlan('safe',danger,options),win=Strategy.choosePlan('win',danger,options);
    if(safe!=='roll'||(win!=='hold'&&win!=='level')||!hold||!roll||!up||
      hold.cost!==0||hold.left!==e.gold||up.level!==e.level+1||up.left!==e.gold-up.cost||
      !integer(roll.max,1,5)||roll.cost!==2*roll.max||roll.left!==e.gold-roll.cost||
      !trial||trial.stopped||trial.level!==e.level||trial.keep!==roll.left||trial.max!==roll.max||
      trial.id!==roll.id||trial.star!==roll.star||window?.keep!==roll.left||
      roll.id===up.id||b.shop.includes(roll.id)||[roll.id,up.id].some(id=>b.tasks?.[id]&&!b.tasks[id].ready)||
      b.pieces.some(p=>p[0]===roll.id&&p[2]===3)||b.pieces.filter(p=>p[0]===up.id).length!==1||
      E.mergeStar(b,roll.id)!==roll.star||!roll.star&&E.benchFull(b))return;
    const field=b.pieces.filter(p=>p[1]==null);
    let before=0;
    for(const [id,,star] of field){
      const unit=db.heroes.find(h=>h.id===id);
      if(!unit)return;
      if(unit.traits.includes(d.trait))before+=Rules.traitWeight(db,d.trait,star);
    }
    if(before>=d.count||before+Rules.traitWeight(db,d.trait,play.tempo.compare.fill.star)<d.count||
      b.traits?.[d.trait]>0&&b.traits[d.trait]!==before)return;
    const funds=Tempo.funds(db,b),hero=db.heroes.find(h=>h.id===roll.id);
    const track=play.money?.tracks?.find(t=>t.id===roll.id);
    if(funds.checking||!track||track.locked||track.unknown||track.uncertain||
      !integer(hero?.price,1,5)||track.price!==hero.price||e.level<hero.price+2||
      !integer(route.carryPrice,1,9)||!integer(trial.reserveGold,0,roll.left)||
      roll.left<funds.protect+Math.max(hero.price,route.carryPrice)||
      up.cost!==E.levelCost(e.xp,funds)||up.left<funds.protect)return;
    const budget=P.levelBudget(e,{...route,funds,target:up.level});
    if(!budget||budget.cost!==up.cost||budget.floor!==up.floor||budget.gap!==up.gap||
      up.now!==(up.gap===0)||up.now!==(win==='level'))return;
    // Store the policies chosen then. Future balance patches must not
    // rewrite the two alternatives when an old game is opened.
    const pair={v:1,safe,win,floor:up.floor,price:hero.price,name:hero.name,star:roll.star};
    if(validPair(d,pair))return pair;
  }
  function validPair(d,p){
    if(d?.version!==1||p?.v!==1||p.safe!=='roll'||!['hold','level'].includes(p.win)||
      !Tempo.turn(d.round)||!Object.hasOwn(modes,d.goal)||!Object.hasOwn(actions,d.kind)||
      ![p.safe,p.win].includes(d.kind)||!integer(d.level,1,9)||!integer(d.gold,1,999)||!integer(d.cost,1,d.gold)||
      !integer(d.slot,1,9)||!integer(d.count,1,28)||!label(d.hero)||!label(d.trait)||
      !validId(d.id)||!validId(d.rollId)||d.id===d.rollId||!label(p.name)||
      !integer(d.max,1,5)||!integer(p.floor,0,d.gold)||!integer(p.price,1,5)||
      ![0,2,3].includes(p.star)||!integer(d.keep,p.price,d.gold-2)||d.keep!==d.gold-2*d.max)return false;
    const gap=d.cost+p.floor-d.gold;
    return p.win==='level'?d.canLevel===true&&gap<=0&&p.star===2:
      d.canLevel===false&&gap>0&&gap<=2*d.max;
  }
  function comparison(d){
    const p=d?.pair;
    if(!validPair(d,p))return null;
    const lvl=d.level+1,threshold=d.cost+p.floor,afterRoll=threshold-d.keep;
    const target='升 '+lvl+' 留 '+p.floor+' 金';
    const safe={title:'最多 D '+d.max+' 次找'+p.name+(p.star?'合 '+p.star+' 星':''),
      detail:d.keep+' 金停。若最后一次来牌，花 '+p.price+' 金买下还剩 '+(d.keep-p.price)+' 金。'+
        '空刷后'+target+(afterRoll>0?'还差 '+afterRoll+' 金。':'仍够。')};
    const gain='补'+d.hero+'开 '+d.count+' '+d.trait;
    const win=p.win==='level'?{title:'花 '+d.cost+' 金升 '+lvl+' 级',
      detail:'升级后剩 '+(d.gold-d.cost)+' 金。确认空位后可'+gain+'。'}:
      {title:'先留 '+d.gold+' 金，不 D',
        detail:'按当时经验，'+target+'还差 '+(threshold-d.gold)+' 金。升级后可'+gain+'。'};
    const condition='若先来'+p.name+'，停 D 核对买牌预算。'+(p.win==='hold'?
      '若单轮掉 12 血，按新血量和余额重算。':'若'+d.hero+'不在备战席，先重新核对补位。');
    return {safe,win,condition};
  }

  function candidate(plan,db){
    const {b,r,play,quest,swap}=plan;
    const {economy:e}=b,compare=play.tempo.compare;
    const fill=compare?.fill,tier=fill?.tier;
    if(!Array.isArray(compare?.options)||compare.options.some(o=>!o||typeof o!=='object'))return;
    const up=compare.options.find(o=>o.key==='level');
    if(!up||!tier||quest||swap||r.offer||play.transfer||play.sell||b.combat||b.draft||b.rolling||
      b.choices?.some(Boolean)||b.shopComplete===false||e.levelHeld||b.funds?.checking||
      !Tempo.turn(b.round)||b.roundHeld||b.previewOnly||!validId(fill.id)||!label(tier.name)||
      !integer(e.gold,0,999)||!integer(e.level,1,9)||!integer(up.cost,1,e.gold)||typeof up.now!=='boolean'||
      fill.level!==e.level+1||up.id!==fill.id||!integer(fill.slot,0,8)||
      !integer(fill.star,1,3)||!Object.hasOwn(modes,b.goal)||!Object.hasOwn(actions,compare.chosen)||
      play.immediate!==play.tempo.action&&play.immediate!==play.tempo.focus)return;
    const hero=db.heroes.find(h=>h.id===fill.id);
    if(!label(hero?.name)||!hero.traits?.includes(tier.name)||!Rules.traitWeight(db,tier.name,fill.star)||
      !db.traits.some(t=>t.name===tier.name&&Rules.tiers(t.numList).includes(tier.count)))return;
    const bench=b.pieces.find(p=>p[1]===fill.slot);
    if(!bench||bench[0]!==fill.id||E.verifiedStar(bench,b)!==fill.star)return;
    const roll=compare.options.find(o=>o.key==='roll');
    const entry={version:1,round:b.round,goal:b.goal,kind:compare.chosen,gold:e.gold,level:e.level,
      cost:up.cost,canLevel:up.now,id:fill.id,hero:hero.name,slot:fill.slot+1,trait:tier.name,count:tier.count};
    if(roll&&validId(roll.id)&&integer(roll.max,1,5)&&roll.left===e.gold-2*roll.max&&roll.left>=0){
      Object.assign(entry,{rollId:roll.id,keep:roll.left,max:roll.max});
      const pair=compareGoals(plan,db,entry);
      if(pair)entry.pair=pair;
    }
    if(integer(e.timer,0,90))entry.seconds=e.timer;
    return entry;
  }

  function tracker(){
    let current,scope,finished=false,score=-1,pending,opened;
    function close(){pending=null;finished=true;}
    function observe(plan,db,scopeKey,frame){
      const {b}=plan,{economy:e}=b;
      pending=null;
      if(!Tempo.turn(b.round)||b.roundHeld||b.previewOnly||frame.held||frame.roundHeld||b.draft||b.rolling||b.choices?.some(Boolean)||
          !Number.isSafeInteger(frame.serial)||!Number.isFinite(frame.at))return;
      if(current&&!finished){
        if(current.round!==b.round||scope!==scopeKey)close();
        else if(frame.at>opened){
          if(!e.levelHeld&&integer(e.level,current.level,10)){
            if(e.level>=current.level+1)current.upgraded=true;
            if(b.combat){
              current.finalLevel=e.level;
              close();
            }else{
              // A bench copy, a previous trait bar or a level forecast is
              // insufficient. Only a new field reading can confirm deployment.
              const field=b.pieces.filter(p=>p[1]==null);
              const deployed=field.some(p=>p[0]===current.id&&E.verifiedStar(p,b));
              if(deployed)current.deployed=true;
              if(deployed&&frame.traits?.[current.trait]>=current.count)current.activated=true;
              else if(deployed&&field.length===e.level&&field.every(p=>E.verifiedStar(p,b))&&
                  frame.traits?.[current.trait]==null){
                const best=new Map();
                for(const [id,,star] of field)best.set(id,Math.max(best.get(id)||0,star));
                let count=0;
                for(const [id,star] of best)if(db.heroes.find(h=>h.id===id)?.traits.includes(current.trait))
                  count+=Rules.traitWeight(db,current.trait,star);
                if(count>=current.count)current.estimated=true;
              }
            }
          }
        }
      }
      const entry=candidate(plan,db);
      if(!entry)return;
      const priority=Number(entry.canLevel)*20+entry.count+Number(entry.kind==='level')*2;
      const improved=priority===score&&entry.pair&&!current?.pair&&!current?.shown&&!finished&&
        current?.round===entry.round&&scope===scopeKey;
      if(priority>score||improved){
        current=entry;score=priority;scope=scopeKey;finished=false;opened=frame.at;
      }
      if(!finished&&current.round===entry.round&&scope===scopeKey&&current.id===entry.id&&
        current.level===entry.level&&current.slot===entry.slot&&current.trait===entry.trait&&
        current.gold===entry.gold&&current.cost===entry.cost&&current.kind===entry.kind&&
        current.rollId===entry.rollId&&current.keep===entry.keep&&current.count===entry.count&&
        current.goal===entry.goal&&current.canLevel===entry.canLevel&&current.pair?.win===entry.pair?.win&&
        current.pair?.floor===entry.pair?.floor&&current.pair?.star===entry.pair?.star&&!current.shown){
        pending={serial:frame.serial,at:frame.at,seconds:entry.seconds,token:++seed};
      }
    }
    function shown(msg,at){
      if(!pending||!msg||!Number.isFinite(at)||at<pending.at||msg.token!==pending.token||
        msg.serial!==pending.serial||msg.round!==current.round)return false;
      if(msg.kind==='level'){
        if(!current.canLevel||msg.id!==current.id||msg.level!==current.level+1||msg.cost!==current.cost)return false;
      }else if(msg.kind==='roll'){
        if(!current.rollId||msg.id!==current.rollId||!integer(msg.keep,current.keep,current.gold-2)||
          (current.gold-msg.keep)%2!==0)return false;
        current.shownKeep=msg.keep;
      }else if(msg.kind!=='hold')return false;
      current.shown=msg.kind;
      if(pending.seconds!=null)current.shownSeconds=Math.max(0,pending.seconds-Math.floor((at-pending.at)/1000));
      pending=null;
      return true;
    }
    return {observe,shown,token:()=>pending?.token,snapshot:()=>current&&{...current,...(current.pair&&{pair:{...current.pair}})},
      interrupt:()=>{pending=null;},clear:()=>{pending=null;current=undefined;scope=null;score=-1;finished=false;}};
  }

  function describe(d){
    if(d?.version!==1||!Object.hasOwn(actions,d.kind)||!Object.hasOwn(modes,d.goal))return;
    const stage=d.count+' '+d.trait,level=d.level+1;
    const offer=d.gold+' 金，升 '+level+' 需 '+d.cost+' 金。备战席第 '+d.slot+' 格有'+d.hero+'，补上能开 '+stage+'。';
    const display=Object.hasOwn(actions,d.shown)?'置顶已显示「'+actions[d.shown]+'」'+
      (d.shown==='roll'&&integer(d.shownKeep,0,999)?'，'+d.shownKeep+' 金停':'')+
      (integer(d.shownSeconds,0,90)?'，当时约剩 '+d.shownSeconds+' 秒':''):'置顶显示情况未知';
    const facts=[];
    if(d.finalLevel)facts.push('开战时 '+d.finalLevel+' 级');
    else if(d.upgraded)facts.push('已读到升 '+level);
    if(d.deployed)facts.push('见到'+d.hero+'上场');
    if(d.activated)facts.push('已读到 '+stage);
    else if(d.estimated)facts.push('按站位估算可开 '+stage);
    else if(d.deployed)facts.push('羁绊未核实');
    else if(d.upgraded)facts.push('上场情况未知');
    const lesson=d.finalLevel===d.level&&d.canLevel&&!d.deployed?
      '下次 D 之前，先看升一级能开哪档羁绊。':'';
    return {title:d.round+' · '+modes[d.goal],offer,
      display:'本机建议'+actions[d.kind]+' · '+display,
      result:(facts.length?facts.join('，'):'后续棋盘未知')+'。'+lesson};
  }
  const api={candidate,tracker,describe,comparison};
  if(typeof module==='object')module.exports=api;else root.DecisionReview=api;
})(globalThis);

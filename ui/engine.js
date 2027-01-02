// Shared by the Windows app and deterministic offline tests.
(function (root) {
  'use strict';
  const strategy=typeof module==='object'?require('./strategy'):root.Strategy;
  const tempo=typeof module==='object'?require('./tempo'):root.Tempo;
  const formation=typeof module==='object'?require('./formation'):root.Formation;
  const unique = a => [...new Set(a)];
  const playable = c => c.heroes.filter(h=>!h.heroType);
  // A provider's illustration is a reference. Never turn it into a sampled
  // stage, a shopping list or a reason to move a piece.
  function openingPlan(db,c,heroes){
    const grid=c.opening;
    if(db.provider!=='datatft'||!db.version||!db.set||c.kind!=='guide'||!db.comps?.includes(c)||
       c.archive||c.imported||!Array.isArray(grid)||grid.length<2||grid.length>7)return null;
    const ids=new Set(),cells=new Set();
    for(const cell of grid){
      const id=cell?.heroId,pos=cell?.position;
      if(typeof id!=='string'||!heroes[id]?.name||ids.has(id)||typeof pos!=='string'||
         !/^[1-4],[1-7]$/.test(pos)||cells.has(pos))return null;
      ids.add(id);
      cells.add(pos);
    }
    const final=new Set(playable(c).map(u=>u.heroId));
    return {ids:[...ids],retained:[...ids].filter(id=>final.has(id))};
  }
  const core = h => h.isCarry || h.isCore || h.isSubCarry;
  const {shopRates,fieldCopy}=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const clamp = x => Math.min(1, Math.max(0,x));
  // One observed position counts once. Keep uncertain identities out of
  // both the instant-upgrade badge and the agent's copy count.
  function readPieces(db,pieces){
    return (pieces||[]).map(p=>fieldCopy(db,p)?['',null,p.star,p.x,p.y,0]:
      [p.name||'',p.slot,p.star,p.x,p.y,p.confidence]);
  }
  function verifiedPosition(p,b){
    const [id,slot,,x,y,confidence]=p;
    if(!id||!b.units.includes(id)||!(confidence>=82))return false;
    if(slot==null?!(Number.isFinite(x)&&Number.isFinite(y)):!(Number.isInteger(slot)&&slot>=0&&slot<9))return false;
    return b.pieces.filter(q=>slot==null?q[1]==null&&q[3]===x&&q[4]===y:q[1]===slot).length===1;
  }
  function verifiedStar(p,b){
    return [1,2,3].includes(p[2])&&verifiedPosition(p,b)?p[2]:null;
  }
  // Two singles prove that the next copy merges. Unnamed two-stars can
  // change the final tier but never provide either of those singles.
  function unnamedStars(b){
    return (b.pieces||[]).filter(p=>!verifiedStar(p,b)).map(p=>[1,2,3].includes(p[2])?p[2]:0).sort();
  }
  function mergeInfo(b,id){
    if(!id)return null;
    const stars=(b.pieces||[]).filter(p=>p[0]===id).map(p=>verifiedStar(p,b));
    if(stars.includes(null)||stars.includes(3)||stars.filter(s=>s===1).length!==2||stars.length>4)return null;
    if(stars.length===4)return {merge:3};
    const hidden=unnamedStars(b).filter(star=>star===0||star===2).length;
    return hidden+stars.length>=4?{merge:0,mergePending:true}:{merge:2};
  }
  function mergeStar(b,id){
    return mergeInfo(b,id)?.merge||0;
  }
  const hasMerge=h=>!!(h?.merge||h?.mergePending);
  const mergeLabel=h=>h?.merge?'可合 '+h.merge+' 星':h?.mergePending?'可合星，买后核对':'';
  const mergePriority=h=>h?.merge||Number(!!h?.mergePending);
  function benchFull(b){
    return (b.pieces||[]).filter(p=>p[1]!=null).length>=9;
  }
  function priceFilters(heroes){
    const prices=unique(heroes.map(h=>h.price).filter(n=>Number.isInteger(n)&&n>0&&n<=15));
    return [0,...prices.sort((a,b)=>a-b)];
  }
  function shopCost(gold,price,funds){
    if(funds?.checking||!Number.isInteger(gold)||!Number.isInteger(price)||price<=0||gold-price<(funds?.protect||0))return null;
    const cap=(funds?.cap??50)/10;
    const left=gold-price,before=Math.min(cap,Math.floor(gold/10)),after=Math.min(cap,Math.floor(left/10));
    return {gold,price,left,before,after,loss:before-after};
  }
  // A shop sighting affects the match even when the player cannot buy the card.
  // Alternatives are priced separately. Recommend at most one purchase per frame.
  function shopOffer(cards,gold,funds){
    if(!cards.length||funds?.checking)return null;
    if(funds?.protect){
      cards=cards.filter(h=>shopCost(gold,h.price,funds));
      if(!cards.length)return null;
    }
    const priced=cards.filter(h=>Number.isInteger(h.price)&&h.price>0);
    if(!Number.isInteger(gold)||!priced.length){
      return {targets:cards.slice(0,3),title:'商店来牌',focus:'商店有 '+cards[0].heroName,detail:'核对金币和费用后再买。'};
    }
    const options=priced.filter(h=>h.price<=gold);
    if(!options.length){
      const first=priced.reduce((a,b)=>a.price<=b.price?a:b);
      const gap=first.price-gold;
      return {targets:[first],title:'金币不足',focus:first.heroName+'还差 '+gap+' 金',detail:'还差 '+gap+' 金，先存钱。'};
    }
    const first=options[0],budget=shopCost(gold,first.price,funds),{left,loss}=budget;
    const focus=hasMerge(first)?first.heroName+mergeLabel(first)+(loss?'，少 '+loss+' 金利息':''):
      loss?'买'+first.heroName+'会少 '+loss+' 金利息':'先拿 '+first.heroName;
    const detail='买'+first.heroName+'后剩 '+left+' 金，'+(loss?'少 '+loss+' 金利息。':'利息不变。');
    return {targets:options.slice(0,3),title:options.length>1?'商店可选':'商店可拿',focus,detail,budget};
  }
  // Every copy has one destination. Reserve finished gear before making new
  // items, then look for single missing components only in the remainder.
  function allocateGear(rows,inventory,items){
    const stock=new Map(),targets=[],ready=[],pending=[],parts=[];
    for(const id of inventory)stock.set(id,(stock.get(id)||0)+1);
    const take=id=>{
      if(!stock.get(id))return false;
      stock.set(id,stock.get(id)-1);
      return true;
    };
    for(const e of rows){
      const item=items[e.equipId];if(!item)continue;
      if(take(item.id))targets.push({...e,type:'owned'});
      else if(!e.opener&&item.synthesis1&&item.synthesis2&&item.synthesis1!=='0'&&item.synthesis2!=='0')
        targets.push({...e,recipe:[item.synthesis1,item.synthesis2]});
    }
    for(const g of targets){
      if(g.type==='owned'){ready.push(g);continue;}
      const [a,b]=g.recipe;
      if(stock.get(a)&&stock.get(b)>Number(a===b)){
        take(a);take(b);
        ready.push({...g,type:'craft'});
      }else pending.push(g);
    }
    for(const g of pending){
      const [a,b]=g.recipe;
      if(take(a)){g.partner=a;g.need=b;}
      else if(take(b)){g.partner=b;g.need=a;}
      if(g.need)parts.push({...g,type:'part'});
    }
    return {ready,pending,parts};
  }
  function gear(c,inventory,items){
    const {ready,parts}=allocateGear(c.equips||[],inventory,items);
    return ready.concat(parts);
  }
  const {age,damage}=tempo;
  function rivalAge(round,rival){
    // A manually pinned comp stays until removed. It supplies no cards,
    // positions, or board strength without a dated observation.
    return !rival.inferred&&!rival.observed?0:age(round,rival.observed);
  }
  function scoutedCopies(rival,id){
    const n=rival.copies?.[id];
    return Number.isInteger(n)&&n>=1&&n<=27?n:0;
  }
  function competition(c,opponents,round){
    const members=playable(c),carry=members.find(h=>h.isCarry)||members.find(h=>h.isCore)||members[0];
    const priority=playable(c).filter(core).map(h=>h.heroId);
    return (opponents||[]).filter(Boolean).flatMap(r=>{
      const shared=carry&&r.units?.includes(carry.heroId);
      const same=r.id===c.compId;
      const overlap=priority.filter(id=>r.units?.includes(id)).length;
      const elapsed=rivalAge(round,r);
      if(!same&&!shared||elapsed>=7)return [];
      const confidence=!r.inferred||shared&&overlap>=2?1:shared?.65:.35;
      return [{...r,pressure:confidence*(elapsed>=4?.4:1),shared:!!shared}];
    });
  }

  // Do not equate having a trait with owning every champion that provides it.
  // The roster's printed thresholds also distinguish "6 护卫" from splash traits.
  // Only automatic team selection needs to tell a deployed carry from a
  // spare one-cost. Keep the library, the actual roster and buy rules intact.
  function directionEvidence(b){
    if(!tempo.turn(b.round)||b.lock)return;
    const stage=Number(b.round.split('-')[0]);
    const singles=new Set(),field=new Map();
    for(const p of b.pieces||[]){
      const star=verifiedStar(p,b);
      if(!star)continue;
      const [id,slot]=p;
      if(slot!=null){
        if(star===1&&b.pieces.filter(v=>v[0]===id).length===1)singles.add(id);
      }else if(star>=2&&b.pieces.filter(v=>v[0]===id&&v[1]==null).length===1)field.set(id,star);
    }
    return {stage,singles,field};
  }
  function directionFit(evidence,units,gears,items){
    const {stage,singles,field}=evidence,early=stage<=2,late=stage>=4;
    let loose=0,weight=0,bonus=0,note='';
    for(const h of units){
      const id=h.heroId;
      if(!core(h)){
        if(singles.has(id)&&[1,2].includes(h.price)&&h.heroStarNum!==3)loose++;
        continue;
      }
      // A pair of components must be available together. A partial recipe
      // or a carousel wish adds no new evidence for this direction.
      const fits=gears.filter(g=>g.heroId===id&&g.type!=='part');
      const gear=fits.find(g=>g.type==='owned')||fits[0],star=field.get(id);
      const role=h.isCarry?1:.6;
      if(gear)weight+=role*fits.reduce((n,g)=>n+(g.type==='owned'?1:.65),0);
      const score=star?role*((late?.105:.065)+(star===3?.04:0)):0;
      if(score>bonus){
        bonus=score;
        note=(h.heroName||'主力')+'已'+(star===3?'三星':'两星');
      }
      if(!note&&gear)note=(gear.type==='owned'?'已有':'可合')+items[gear.equipId].name;
    }
    // An early core item can be a lead even before the first target arrives.
    // Once the board is established it cannot erase a zero-overlap penalty.
    const kit=Math.min(1.5,weight);
    const lead=late?0:early?(field.size?.65:1):.45;
    return {loose:loose*(late?.7:.55),bonus:bonus+kit*(early?.12:late?.025:.06),
      missing:.3*(1-Math.min(1,kit)*lead),note};
  }
  // Candidate tiles are not owned augments. Unknown ids cannot unlock a guide.
  function missingConditions(db,c,b){
    const selected=b.augments||[];
    return (c.conditions||[]).filter(t=>!selected.includes(String(t.value))||
      t.type==='hex'&&!db.hex?.[t.value]?.trim());
  }
  function rank(db,board,options={}) {
    const funds=tempo.funds(db,board);
    const have = new Set(board.units || []);
    const shop = new Set(board.shop || []);
    const merges=new Map([...shop].filter(id=>have.has(id)).map(id=>[id,mergeInfo(board,id)]));
    const observed = Object.entries(board.traits || {});
    const hasBoard = !!(have.size || observed.length);
    const pool = options.pool??db.comps.filter(c => !options.codesOnly || c.gameCode || c.compId===board.lock);
    if(!options.pool&&options.target?.imported&&board.lock===options.target.compId)pool.push(options.target);
    const items = board.items?.length?Object.fromEntries(db.items.map(i=>[i.id,i])):{};
    const count = (f) => Math.max(1,db.comps.filter(f).length);
    const frequency = Object.fromEntries(observed.map(([name])=>[name,count(c=>c.traits.some(t=>t.name===name))]));
    const full=benchFull(board);
    const evidence=options.auto&&directionEvidence(board);
    const results = pool.map(c=>{
      const units=playable(c);
      const matched=units.filter(h=>have.has(h.heroId));
      const buying=units.filter(h=>!have.has(h.heroId)&&shop.has(h.heroId)&&!board.tasks?.[h.heroId]?.blocked);
      const upgrades=matched.filter(h=>merges.get(h.heroId)&&!board.tasks?.[h.heroId]?.blocked&&
        (h.heroStarNum===3||!board.pieces.some(p=>p[0]===h.heroId&&p[2]>=2)))
        .map(h=>({...h,...merges.get(h.heroId)})).sort((a,b)=>mergePriority(b)-mergePriority(a));
      const missing=units.filter(h=>!have.has(h.heroId)).sort((a,b)=>
        Number(core(b))-Number(core(a)) || Number(shop.has(b.heroId))-Number(shop.has(a.heroId)) ||
        Number(b.isCarry)-Number(a.isCarry) || a.price-b.price);
      const overlap=[];
      let traitMatch=0,traitTotal=0;
      for (const [name,n] of observed) {
        const trait=c.traits.find(t=>t.name===name);
        const weight=(n===0 ? 1.45 : Math.min(n,6))*(1+Math.log(db.comps.length/frequency[name])*.46);
        traitTotal+=weight;
        if(!trait)continue;
        const target=trait.num || 1;
        const coverage=n ? Math.min(1,target/n) : 1;
        const factor=.69+.31*Math.min(target/5,1);
        traitMatch+=weight*factor*coverage;
        overlap.push({name,n,target,weight:weight*factor*coverage});
      }
      overlap.sort((a,b)=>b.weight-a.weight);
      // Allocate each component once, in the same order as the handoff plan.
      const gears=board.items?.length?gear({equips:units.slice().sort((a,b)=>
        Number(!!b.isCarry)-Number(!!a.isCarry)||Number(!!core(b))-Number(!!core(a)))
        .flatMap(h=>(c.equips||[]).filter(e=>e.heroId===h.heroId))},board.items,items):[];
      const good=gears.filter(e=>e.type!=='part').length;
      const direction=evidence&&!units.some(h=>board.tasks?.[h.heroId]?.blocked)?
        directionFit(evidence,units,gears,items):null;
      const loose=direction?.loose||0;
      const pick=matched.reduce((sum,h)=>sum+(h.isCarry?1.64:core(h)?1.36:1),0)-loose;
      const ownedScore=have.size ? .64*(matched.length-loose)/have.size+.36*clamp(pick/Math.min(have.size*1.42,units.length)) : 0;
      const matchT=traitTotal ? traitMatch/traitTotal : 0;
      const w=have.size && traitTotal ? Math.min(.76,.42+.085*have.size) : (have.size ? 1 : 0);
      const fit=ownedScore*w+matchT*(1-w);
      // The guide feed publishes rates but no sample counts. Use a neutral
      // confidence prior instead of inferring a sample size from popularity.
      const reliability=Number.isFinite(c.sampleCount)?c.sampleCount/(c.sampleCount+120):0;
      const stats=reliability&&Number.isFinite(c.top4Rate)&&Number.isFinite(c.avgPlacement)?
        clamp(.5+reliability*((c.top4Rate-50)/42+(4.5-c.avgPlacement)*.24)):.5;
      const shopScore=Math.min(1,buying.reduce((s,h)=>s+(core(h)?.53:.25),0));
      const contested=competition(c,board.rivals,board.round);
      const pressure=contested.reduce((n,r)=>n+r.pressure,0);
      const selected=board.augments||[];
      const required=missingConditions(db,c,board);
      const common=selected.filter(id=>c.augments?.includes(db.hex[id]));
      const discount=(Number.isFinite(c.sampleCount)&&c.sampleCount<50?.05:0)+(required.length?.085:0);
      let score=hasBoard ? fit*.76+stats*.16+shopScore*.08-discount : stats-discount;
      if(hasBoard&&!overlap.length&&!matched.length)score-=direction?.missing??.3;
      if(direction)score+=direction.bonus;
      score+=Math.min(.21,good*.079+(gears.length>good?.021:0))+
        .072*common.length+.17*(c.conditions.length-required.length)-Math.min(.32,.1*pressure+(pressure>=2?.04:0));
      if(board.goal==='win'&&Number.isFinite(c.topRate))score+=clamp(c.topRate/35)*.105;
      if(board.goal==='safe')score+=clamp(((c.top4Rate??0)-40)/25)*.09+Math.min(.06,pick*.014);
      const gate=board.tasks?.[units.find(h=>h.isCarry)?.heroId];
      if(hasBoard&&gate&&!gate.ready){
        if(gate.low)score-=Math.min(.08,(gate.min-gate.level)*.02);
        if(gate.deadline)score-=.12;
      }
      if(units.some(h=>board.tasks?.[h.heroId]?.blocked))score-=.35;
      if(board.lock===c.compId)score+=4;
      return {c,matched,buying,funds,direction:direction?.note,offer:shopOffer(full?upgrades:[...upgrades,...buying],board.economy?.gold,funds),missing,overlap,score,hasBoard,fit,gears,contested,pressure,common,required};
    });
    return results.sort((a,b)=>{
      if(options.sort==='pick')return (b.c.pickRate??-1)-(a.c.pickRate??-1);
      if(options.sort==='avg')return (a.c.avgPlacement??Infinity)-(b.c.avgPlacement??Infinity);
      if(options.sort==='top4') return b.c.top4Rate-a.c.top4Rate || b.c.sampleCount-a.c.sampleCount;
      if(options.sort==='win') return b.c.topRate-a.c.topRate || b.c.sampleCount-a.c.sampleCount;
      if(options.sort==='sample') return b.c.sampleCount-a.c.sampleCount;
      const pinned=board.lock?Number(b.c.compId===board.lock)-Number(a.c.compId===board.lock):0;
      if(!options.pool&&!hasBoard&&db.provider==='datatft'&&!options.target){
        // In the library, keep the published guide order. Conditional roster
        // groups are a separate population, with no comparable tier.
        return pinned||Number(b.c.kind==='guide')-Number(a.c.kind==='guide');
      }
      return pinned || b.score-a.score || b.c.sampleCount-a.c.sampleCount;
    });
  }

  // Suppress a short missing-frame flicker. Expire the board after sustained loss.
  function stabilize(state,frame,now) {
    if(!frame?.match) return state && now-state.time<6800 ? {...state,held:true} : null;
    const board={...frame,units:unique(frame.units || []),shop:unique(frame.shop || []),traits:{...frame.traits}};
    if(state && now-state.time<5000) {
      for(const t of Object.keys(board.traits)) {
        if(!board.traits[t] && state.board.traits[t] && now-(state.countTime[t]||0)<4300) board.traits[t]=state.board.traits[t];
      }
    }
    const countTime={};
    for(const [t,n] of Object.entries(frame.traits)) countTime[t]=n?now:state?.countTime[t]||0;
    return {board,time:now,countTime,held:false};
  }
  function choose(db,b,r,ids){
    return ids.map((id,i)=>{
      const a=db.augments?.find(h=>h.id===id),name=db.hex[id];
      if(!name||!r)return null;
      const why=[],d=a?.descText||'',hp=b.economy?.hp,lvl=b.economy?.level;
      let score=0;
      if(r.c.conditions.some(t=>String(t.value)===id)){score+=100;why.push('目标阵容需要');}
      if(r.c.augments?.includes(name)){score+=33;why.push('该阵容常用');}
      const members=playable(r.c).map(h=>h.heroName);
      const trait=r.c.traits.find(t=>name.includes(t.name)||d.includes('【'+t.name+'】'));
      if(trait){score+=24;why.push('契合'+trait.name);}
      if(members.some(n=>n.length>=2&&name.includes(n))){score+=22;why.push('核心弈子相关');}
      if(/金币|经验值|免费.*刷新|利息/.test(d)){
        const early=(lvl??6)<7&&(hp??70)>40;
        score+=early?15:4;why.push(early?'前期补经济':'提供经济');
      }
      if(/装备|散件|神器/.test(d)){score+=b.items?.length>=4?5:13;why.push('补充装备');}
      if(/伤害|攻速|攻击|护盾|生命值|法术|治疗/.test(d)){
        const low=hp!=null&&hp<42;score+=low?23:10;why.push(low?'低血量优先战力':'补战力');
      }
      return {id,i,name,score,why:why.join(' · ')||'暂无明显关联',desc:d};
    }).filter(Boolean).sort((a,b)=>b.score-a.score||a.i-b.i);
  }
  function transition(db,b,r){
    const n=b.economy?.level;
    if(!n||!r)return null;
    const personal=formation.review(db,b,r.c);
    if(personal)return personal;
    const stage=r.c.steps?.find(s=>s.peopleNum===n);
    const members=new Set(playable(r.c).map(h=>h.heroId));
    const matches=(stage?.builds||[]).flatMap(p=>{
      const ids=p.heroes.map(h=>h.heroBaseId);
      // A sample is one complete option. Never merge incompatible builds or
      // suggest a missing unlock just because it appears in a popular lineup.
      if(!(p.sampleCount>0)||!ids.length||ids.length>n||new Set(ids).size!==ids.length||
        p.heroes.some(h=>h.heroType)||ids.some(id=>!id||db.heroes&&!db.heroes.some(h=>h.id===id)||
          b.tasks?.[id]&&!b.tasks[id].ready))return [];
      const have=ids.filter(id=>b.units.includes(id));
      const need=ids.filter(id=>!have.includes(id)).sort((a,c)=>Number(b.shop.includes(c))-Number(b.shop.includes(a)));
      const now=need.filter(id=>b.shop.includes(id)&&shopCost(b.economy?.gold,db.heroes?.find(h=>h.id===id)?.price,b.funds||r.funds));
      const ready=(r.gears||[]).filter(g=>g.type!=='part'&&ids.includes(g.heroId)).length;
      const value=have.length*2+need.filter(id=>b.shop.includes(id)).length*.6+
        now.length*.35+ready*.35+ids.filter(id=>members.has(id)).length*.08+Math.log1p(Number(p.sampleCount||0))*.1;
      return {value,need,have,ids,n,sample:p.sampleCount,build:p.heroes};
    });
    return matches.sort((a,b)=>b.value-a.value)[0]||null;
  }
  // A missing portrait isn't evidence that a held unit needs more copies.
  function recruits(db,b,r,review,route){
    const team=playable(r.c),targets=[];
    for(const h of team){
      const id=h.heroId,held=b.units.includes(id);
      if(b.tasks?.[id]?.blocked||review?.personal&&b.tasks?.[id]&&!b.tasks[id].ready)continue;
      const stars=(b.pieces||[]).filter(p=>p[0]===id).map(p=>verifiedStar(p,b));
      const card=route?.plan?.byId.get(id);
      if(held&&(!stars.length||stars.includes(null)||Math.max(...stars)>=(h.heroStarNum===3&&!card?.contested?3:2)))continue;
      targets.push({...h,merge:0,...held&&mergeInfo(b,id),role:held?'升星':h.isCarry?'主力':core(h)?'核心':'补阵'});
    }
    for(const id of review?.personal?review.ids:review?.need||[]){
      if(team.some(h=>h.heroId===id)||b.tasks?.[id]?.blocked)continue;
      const held=b.units.includes(id),merge=held?mergeStar(b,id):0;
      const target=review.personal?review.slots.find(p=>p.id===id).stars:0;
      if(held&&(!review.personal||!merge||merge>(target||2)))continue;
      const h=db.heroes?.find(h=>h.id===id);
      if(h)targets.push({heroId:id,heroName:h.name,price:h.price,merge,role:held?'升星':review?.carry===id?'过渡主 C':'过渡'});
    }
    const priority=h=>{
      const card=route?.plan?.byId.get(h.heroId);
      const ready=card?.items.length||0;
      const phase=review?.personal&&review.ids.includes(h.heroId)?(review.carry===h.heroId?22:10):0;
      return phase+Number(!!core(h)||card?.id===route?.plan?.lead?.heroId&&!!card)*8+Number(h.role==='升星')*4+
        Number(review?.ids.includes(h.heroId)||false)*2+Number(!!h.isCarry)+Math.min(ready,2)*3+
        (card&&card.h===route.plan.front&&route.plan.urgent?4:0)+(card?.sample||0);
    };
    return targets.sort((a,c)=>mergePriority(c)-mergePriority(a)||priority(c)-priority(a)||a.price-c.price);
  }
  // Only an actual finished item counts. Two available components or a
  // recommendation for some other unit are not a transferable item.
  function pivotGear(db,b,c,ids){
    if(!b.items?.length||!db?.items)return [];
    const wanted=new Set((c.equips||[]).filter(e=>ids.has(e.heroId)).map(e=>e.equipId));
    return unique(b.items).filter(id=>wanted.has(id)).sort()
      .map(id=>db.items.find(i=>i.id===id&&i.type==='成型装备'&&i.name)).filter(Boolean);
  }
  function pivotNames(cards){
    return cards.slice(0,3).map(h=>h.heroName).join('、')+(cards.length>3?'等':'');
  }
  // Advisory only. Recompute the price of changing direction from the
  // current hand, never from a previous ranking, shop or sample build.
  function reconsider(b,r,rows,db){
    if(!b.lock||r.c.compId!==b.lock||b.combat||b.rolling||b.draft||b.choices?.some(Boolean))return null;
    const held=new Set(b.units),team=playable(r.c),main=team.find(h=>h.isCarry),carry=main?.heroId;
    if(!carry||held.has(carry)&&(b.pieces||[]).some(p=>p[0]===carry&&p[2]>=2))return null;
    const gate=b.tasks?.[carry],{hp,level}=b.economy||{};
    if(gate?.conflict)return null;
    const urgent=Number.isInteger(hp)&&hp>0&&hp<=35&&Number.isInteger(level)&&level>=7&&!held.has(carry);
    const blocked=gate?.blocked||gate?.deadline&&!gate.ready;
    // A manually recorded composition is a warning, not a counted copy.
    // A dated observation needs independent card evidence for this carry.
    const recorded=t=>!t.inferred&&!t.observed;
    const rivals=competition(r.c,b.rivals,b.round).filter(t=>recorded(t)||t.shared&&scoutedCopies(t,carry)>0);
    const manual=rivals.filter(recorded).length;
    const pressure=rivals.reduce((sum,t)=>sum+t.pressure,0)>=1.5;
    const source=manual===rivals.length?'手动记录有同行':manual?'手动记录和侦察提示同行':'近期侦察见同行';
    const why=gate?.blocked?'主力形态互斥':blocked?'已过期限，主力未确认':urgent?'血量低，主力未到':pressure?source:'';
    if(!why)return null;
    const owned=team.filter(h=>held.has(h.heroId));
    if(!blocked&&owned.length===team.length)return null;
    for(const x of rows.slice(1,5)){
      const units=playable(x.c),lead=units.find(h=>h.isCarry),alt=lead?.heroId;
      if(!alt||alt===carry||x.c.compId===b.lock||x.pressure>=.5||x.required.length||
        competition(x.c,b.rivals,b.round).reduce((sum,t)=>sum+t.pressure,0)>=.5||
        x.c.conditions?.some(t=>t.type&&t.type!=='hex'||!b.augments?.includes(String(t.value))))continue;
      if(units.some(({heroId:id})=>{
        const t=b.tasks?.[id];
        return t?t.blocked||!t.ready:!held.has(id)&&db?.heroes?.find(h=>h.id===id)?.unlock;
      }))continue;
      const ids=new Set(units.map(h=>h.heroId)),gear=pivotGear(db,b,x.c,ids);
      const keep=units.filter(h=>held.has(h.heroId)),drop=owned.filter(h=>!ids.has(h.heroId));
      if(!keep.length&&!gear.length||!blocked&&keep.length<owned.length-1)continue;
      if(urgent&&(!held.has(alt)||keep.length<owned.length+2))continue;
      // Shared support alone does not justify chasing a different carry.
      if(!blocked&&!urgent&&!held.has(alt)&&!gear.length&&keep.every(h=>owned.some(a=>a.heroId===h.heroId)))continue;
      const partners=keep.filter(h=>h.heroId!==alt);
      const reuse=partners.length?'可留'+pivotNames(partners):gear.length?'已有成装'+gear[0].name:'';
      const missing=units.filter(h=>core(h)&&!held.has(h.heroId));
      const gap=held.has(alt)?'主力'+lead.heroName+'已在手':'还缺主力'+lead.heroName;
      const need=held.has(alt)&&missing.length?'还缺核心'+pivotNames(missing):'';
      const cost=drop.length?pivotNames(drop)+'不在新阵名单。':'';
      const check=!held.has(alt)?'新主力到手前，先别拆现有阵容':
        gear.length?'如果成装用不上，先别急着转':missing.length?'核心没补齐前，先用现有阵容过渡':'先看看新主力的星级和装备';
      const detail=[reuse,gap,need].filter(Boolean).join('，')+'。'+cost+check+'。';
      const risk=!held.has(carry)&&why===source&&main.heroName?why+'，'+main.heroName+'还没到':why;
      const reason=risk.length<=25?risk:why;
      // No player identity, time, round, fluctuating balance or sample rank.
      const facts=cards=>cards.map(h=>h.heroId).sort();
      const stars=(b.pieces||[]).filter(p=>p[0]===alt).map(p=>verifiedStar(p,b)).filter(Boolean);
      const signature=JSON.stringify([b.lock,x.c.compId,carry,alt,why,facts(team),facts(units),
        facts(keep),facts(drop),facts(missing),gear.map(i=>i.id),Math.max(0,...stars)]);
      return {id:x.c.compId,name:x.c.name,reason,detail,signature};
    }
    return null;
  }
  // Recompute at each observed turn. Do not assume future rolls, income or wins.
  function route(b,r,rows,history=[]){
    const {gold,level,hp,xp}=b.economy||{};
    const plan=strategy.assess(api,b,r,history);
    const {lead:carry,focus,stable,target}=plan;
    const low=hp!=null&&hp<=35,gate=b.tasks?.[carry.heroId];
    const funds=b.funds||r.funds||{protect:0,cap:50,name:''};
    const floor=gold==null?null:Math.max(funds.protect,Math.min(low?10:funds.cap,funds.cap,Math.floor(gold/10)*10));
    const cost=tempo.levelCost(xp,funds);
    const rolls=gold==null||!carry.price?null:Math.floor(Math.max(0,gold-floor-carry.price)/2);
    const pivot=!b.lock&&r.pressure>=1.5&&rows.slice(1).find(x=>x.pressure<.6&&!x.required.length&&
      !playable(x.c).some(h=>b.tasks?.[h.heroId]?.blocked)&&(x.matched.length||x.gears.some(g=>g.type!=='part')));
    const next=gate&&!gate.ready?gate.conflict?gate.note:gate.blocked?'主力互斥，先用过渡牌':gate.next||gate.note:
      low?'先补两星前排，稳血后停搜':level!=null&&level<target?
      (cost==null?'先攒钱升人口':'升一级约 '+cost+' 金')+' · 目标 '+target+' 级':
      rolls==null?'看金币再决定搜牌次数':rolls?'留买牌钱，最多 D '+rolls+' 次':'攒钱，先不 D';
    const later=pivot?'仍有同行，考虑 '+pivot.c.name:r.pressure>=1.5?'主力两星就停，避免硬追三':
      gate&&!gate.ready?'解锁后再搜主力':stable?'升级后按新人口补目标弈子':focus?'来牌顺再追三，同行多就停':'主力两星后再升人口';
    return {plan,target,funds,floor,rolls,cost,next,later,carryPrice:carry.price,focus:focus?.heroId||'',pivot:pivot?.c?.compId||''};
  }
  // Candidate hints use remaining *field* trait counts. Bench copies never
  // consume a trait. Do not promote an inferred hint to a held unit.
  function possible(heroes,b){
    const traits=b.traits||{};
    if(Object.keys(traits).length<2)return [];
    const active=new Set((b.pieces||[]).filter(p=>p[0]&&p[1]==null).map(p=>p[0]));
    const remaining={...traits};
    for(const h of heroes)if(active.has(h.id))for(const t of h.traits){
      if(traits[t]>0)remaining[t]=Math.max(0,remaining[t]-1);
    }
    return heroes.filter(h=>!b.units.includes(h.id)&&!b.tasks?.[h.id]?.blocked&&h.traits.length>=2&&
      h.traits.every(t=>t in traits&&(!traits[t]||remaining[t]>0)))
      .map(h=>({h,score:h.traits.reduce((n,t)=>n+(remaining[t]>0?1+1/remaining[t]:.3),0)}))
      .sort((a,b)=>b.score-a.score).slice(0,5).map(row=>row.h);
  }
  // Mirror data::share_texts for direct pastes into the import field.
  function shareId(token){
    if(!/^[A-Za-z0-9+/]{40}$/.test(token))return false;
    try{return /^\d{30}$/.test(atob(token));}catch{return false;}
  }
  function splitShares(raw){
    if(!raw||raw.length>12288)return [];
    const s=raw.replace(/[\u200b\ufeff\u2060]/g,'').replaceAll('＃','#');
    const marks=[...s.matchAll(/【阵容码】|〖阵容码〗/g)];
    if(!marks.length||marks.length>8)return [];
    const result=[];
    for(const [i,m] of marks.entries()){
      const block=s.slice(m.index+m[0].length,marks[i+1]?.index).trimStart();
      const match=block.match(/^#([^#]*)#\s*([A-Za-z0-9+/=_-]+)/);
      if(!match)return [];
      const title=match[1].replace(/[\r\n]/g,'').trim();
      let token=match[2],joined=token,rest=block.slice(match[0].length);
      while(joined.length<40){
        const part=rest.match(/^\s+([A-Za-z0-9+/=_-]+)/);
        if(!part)break;
        joined+=part[1];
        rest=rest.slice(part[0].length);
      }
      if(shareId(joined))token=joined;
      if([...title].length>100||token.length<8||token.length>200)return [];
      result.push(m[0]+'#'+title+'#'+token);
    }
    return result;
  }
  // Share payloads identify a remote lineup. Titles are editable and never identify a team.
  function resolveCode(raw,db){
    const s=raw.trim(),found=splitShares(s);
    if(found.length>1)return {error:'请选择一套阵容'};
    const token=found[0]?.split('#').at(-1)||(/^[A-Za-z0-9+/=_-]{8,200}$/.test(s)?s:'');
    if(!token)return {error:'请粘贴完整阵容码'};
    const options=db.comps.filter(c=>c.gameCode?.split('#').at(-1)===token);
    if(options.length===1)return {team:options[0]};
    if(options.length>1)return {error:'阵容库有重复编码，请先更新数据'};
    if(found.length&&shareId(token))return {code:found[0]};
    return {error:'请核对完整的游戏分享码'};
  }
  function customTeam(code,raw,db,preview=false){
    const words=raw.trim().split(/[\s,，、;；]+/).filter(Boolean);
    if(preview){
      if(!words.length||words.length>formation.capacity)return {error:'请按棋盘空位填写本阶段弈子'};
    }else if(words.length<2||words.length>formation.capacity)return {error:'请至少填入 2 名弈子，名单不能超过棋盘格数'};
    const heroes=[],counts=new Map();
    for(const word of words){
      const exact=db.heroes.filter(h=>h.name===word);
      const matches=exact.length?exact:db.heroes.filter(h=>[h.baseName,...(h.formLabels||[]),...(h.aliases||[])].some(a=>a&&a.toLowerCase()===word.toLowerCase()));
      const h=matches[0];
      if(matches.length>1)return {error:word+' 有多个形态，请写全名，例如 '+matches.map(h=>h.name).slice(0,3).join(' 或 ')};
      if(!matches.length)return {error:'请核对本赛季弈子名或形态 · '+word};
      if(heroes.some(u=>u.heroId===h.id))return {error:'重复弈子 · '+h.name};
      for(const name of h.traits)counts.set(name,(counts.get(name)||0)+1);
      heroes.push({heroId:h.id,heroName:h.name,price:h.price,isCarry:!heroes.length,isCore:!heroes.length,heroType:0});
    }
    const traits=Array.from(counts,([name,num])=>({name,num})).sort((a,b)=>b.num-a.num);
    return {team:{imported:true,compId:'imported',name:heroes[0].heroName+' · 自选',gameCode:code,
      heroes,traits,conditions:[],steps:[],augments:[],equips:[],sampleCount:0,tier:'',top4Rate:null,topRate:null,avgPlacement:null}};
  }
  // Keep the publisher's guide ranking separate from conditional roster
  // samples, which cannot be used as an overall popularity ranking.
  function onChart(c,min){
    return c.kind==='guide'||(!c.kind&&c.sampleCount>=min);
  }
  function leaderboard(db,sort='fit'){
    const min=Number.isSafeInteger(db.rankMinSample)?db.rankMinSample:50;
    const all=rank(db,{}, {sort:sort==='fit'?'pick':sort});
    return {min,rows:all.filter(r=>onChart(r.c,min))};
  }
  const api={levelCost:tempo.levelCost,leaderboard,onChart,profile:c=>strategy.profile(api,c),openingPlan,splitShares,resolveCode,customTeam,recruits,reconsider,possible,route,age,damage,rivalAge,scoutedCopies,rank,missingConditions,stabilize,playable,core,unique,gear,allocateGear,choose,transition,competition,shopOffer,shopCost,priceFilters,shopRates,readPieces,verifiedPosition,verifiedStar,unnamedStars,mergeInfo,mergeStar,mergePriority,mergeLabel,hasMerge,benchFull};
  if(typeof module!=='undefined' && module.exports) module.exports=api;
  else root.Engine=api;
})(globalThis);

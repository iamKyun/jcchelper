'use strict';
// Pure, bounded decisions. Called on a changed full board, never from the rapid shop loop.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const Strategy=typeof module==='object'?require('./strategy'):root.Strategy;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const catalog=new WeakMap();
  function index(db){
    if(!catalog.has(db))catalog.set(db,{
      h:Object.fromEntries(db.heroes.map(h=>[h.id,h])),
      i:Object.fromEntries(db.items.map(i=>[i.id,i])),
      tiers:Object.fromEntries(db.traits.map(t=>[t.name,Rules.tiers(t.numList)]))
    });
    return catalog.get(db);
  }
  const trusted=(p,b)=>!!E.verifiedStar(p,b);
  const copies=p=>3**(p[2]-1);
  function counts(field,h,db){
    const traits={},stars=new Map();
    for(const [id,,star] of field)stars.set(id,Math.max(star,stars.get(id)||0));
    for(const [id,star] of stars)for(const name of new Set(h[id]?.traits)){
      const added=Rules.traitWeight(db,name,star);
      if(added)traits[name]=(traits[name]||0)+added;
    }
    return traits;
  }
  function swapCost(observed,before,after,tiers,lost,traits=[]){
    // Don't explain a breakpoint if the live trait bar disagrees with our
    // count. Extra emblems and variant forms can make the price unknowable.
    const losses=[];
    for(const trait of new Set(lost)){
      const from=before[trait]||0,to=after[trait]||0;
      const at=tiers[trait].filter(k=>k<=from).at(-1);
      if(!at||to>=at||observed[trait]>0&&observed[trait]!==from)return;
      losses.push({trait,at});
    }
    for(const trait of traits){
      const from=before[trait]||0,to=after[trait]||0;
      const at=tiers[trait]?.find(k=>k>from);
      if(from>0&&to>from&&to<at&&!(observed[trait]>0&&observed[trait]!==from))
        return {losses,partial:{trait,from,to,at}};
    }
    return {losses};
  }
  function swaps(db,b,r,review,watch,protectedIds){
    const {h,tiers}=index(db),roster=E.playable(r.c),members=new Set(roster.map(u=>u.heroId));
    const field=b.pieces.filter(p=>p[1]==null),bench=b.pieces.filter(p=>p[1]!=null);
    const usable=p=>trusted(p,b)&&h[p[0]];
    const certain=p=>usable(p)&&b.pieces.filter(v=>v[0]===p[0]).length===1;
    const before=counts(field.filter(usable),h,db);
    const planned=new Set(review?.personal?review.ids:[]);
    const watched=new Set(watch),protect=new Set([...watch,...protectedIds,...members,...(review?.ids||[]),...(review?.nextIds||[])]);
    const plans=[],tradeoffs=[],level=b.economy.level;
    const safe=!b.combat&&!b.rolling&&!b.draft&&!b.choices?.some(Boolean)&&field.length>0&&
      field.every(usable)&&level>0&&field.length<=level;
    const clearField=safe&&field.length===level&&new Set(field.map(u=>u[0])).size===level;
    if(safe)for(const p of bench.filter(certain)){
      const id=p[0],member=roster.find(u=>u.heroId===id);
      if(!member&&!review?.ids.includes(id)||b.tasks[id]&&!b.tasks[id].ready)continue;
      if(planned.size&&!planned.has(id)&&field.length>=level)continue;
      for(const off of field.length<level?[null]:field){
        if(off&&planned.has(off[0]))continue;
        if(off&&off[0]===review?.priorCarry&&id!==review.carry&&!field.some(f=>f[0]===review.carry))continue;
        if(off&&review?.personal){
          const prior=review.priorSlots.find(u=>u.id===off[0]);
          const receiver=prior?.items.length&&review.slots.find(u=>u.items.some(item=>prior.items.includes(item)));
          if(receiver&&receiver.id!==id&&!field.some(f=>f[0]===receiver.id))continue;
        }
        if(off&&(!certain(off)||off[2]>p[2]||off[2]===3||protectedIds.includes(off[0])||
          watched.has(off[0])||roster.some(u=>u.heroId===off[0]&&E.core(u))))continue;
        const after=counts([...field.filter(v=>v!==off),p],h,db),gains=[],lost=[];
        let tier,uncertainGain=false;
        for(const name of new Set([...Object.keys(before),...Object.keys(after)])){
          const was=b.traits[name]>0?b.traits[name]:before[name]||0;
          const now=Math.max(0,was+(after[name]||0)-(before[name]||0));
          const levels=tiers[name]||[];
          for(const k of levels){
            const gained=was<k&&now>=k;
            // Early leveling needs the same breakpoint from both the field
            // and the visible counter. A one-step personal trait cannot justify it.
            if(!off&&gained!==((before[name]||0)<k&&(after[name]||0)>=k))uncertainGain=true;
            if(gained){
              gains.push(k+name);
              if((k>1||levels.length>1)&&(!tier||k>tier.count))tier={name,count:k};
            }
            if(was>=k&&now<k)lost.push(name);
          }
        }
        if(uncertainGain)tier=undefined;
        if(lost.length){
          // A transition unit may be worth keeping. Keep this explanation
          // separate from valid actions, sale hints and the agent's candidates.
          if(off&&member&&!members.has(off[0])&&!gains.length&&off[2]===p[2]&&clearField){
            const cost=swapCost(b.traits,before,after,tiers,lost,h[id].traits);
            if(cost)tradeoffs.push({id,off:off[0],slot:p[1],star:p[2],...cost});
          }
          continue;
        }
        if(off&&!member&&members.has(off[0]))continue;
        if(off&&!gains.length&&(!member&&!planned.has(id)||protect.has(off[0])))continue;
        const handoff=off&&off[0]===review?.priorCarry&&id===review?.carry;
        const score=Number(!!handoff)*6+Number(planned.has(id))*12+Number(id===review?.carry)*8+gains.length*8+Number(!!member)*3+Number(!!member&&!!E.core(member))*4+
          (p[2]-(off?.[2]||0))*3-(off?h[off[0]].price:0)*.25;
        plans.push({id,off:off?.[0],slot:p[1],star:p[2],offStar:off?.[2],score,gains,tier,
          reason:gains.length?'开 '+gains.join('、'):handoff?review.phase+'主 C 接装':planned.has(id)?'按'+review.phase+'棋盘补位':off?'补目标阵容':'补空位'});
      }
    }
    const best=plans.sort((a,c)=>c.score-a.score)[0];
    const sale=bench.length===9&&new Set(bench.map(p=>p[1])).size===9&&safe?bench.filter(p=>usable(p)&&p[5]>=94&&p[2]===1&&!protect.has(p[0])&&
      !b.pieces.some(x=>x!==p&&x[0]===p[0])&&!b.shop.includes(p[0])&&!b.tasks[p[0]]?.fromPanel)
      .sort((a,c)=>h[a[0]].price-h[c[0]].price)[0]:null;
    return {best,tradeoffs,breakpoint:plans.find(p=>p.tier&&!p.off),sale:sale?{id:sale[0],slot:sale[1]}:null,bench:bench.map(p=>({
      slot:p[1],id:usable(p)?p[0]:'',flag:p[1]===best?.slot?'上场':p===sale?'可卖':usable(p)&&protect.has(p[0])?'保留':''
    }))};
  }
  function equipment(db,b,r,review,transfer,quest){
    const {h,i}=index(db),members=E.playable(r.c),ordered=members.slice().sort((a,c)=>Number(!!c.isCarry)-Number(!!a.isCarry)||Number(!!E.core(c))-Number(!!E.core(a)));
    const rows=ordered.flatMap(u=>(r.c.equips||[]).filter(e=>e.heroId===u.heroId&&h[e.heroId]));
    const deployed=b.pieces.filter(p=>p[1]==null&&p[0]!==transfer?.remove&&trusted(p,b)&&
      b.pieces.filter(q=>q[0]===p[0]&&q[1]==null).length===1);
    // A saved recipient can hold a final item temporarily. Never allocate an
    // inventory copy twice or synthesize an opener-only item for a missing unit.
    const stage=review?.personal?review.slots:[];
    const stageRows=[];
    for(const p of stage){
      if(p.id===transfer?.remove||!(deployed.some(v=>v[0]===p.id)||transfer?.add===p.id))continue;
      for(const equipId of p.items){
        const own=rows.findIndex(e=>e.heroId===p.id&&e.equipId===equipId);
        if(own>=0){stageRows.push(...rows.splice(own,1));continue;}
        const loan=rows.findIndex(e=>e.equipId===equipId&&!b.units.includes(e.heroId)&&transfer?.add!==e.heroId);
        if(loan>=0){
          const [e]=rows.splice(loan,1);
          stageRows.push({...e,holder:p.id});
        }else if(!rows.some(e=>e.equipId===equipId)&&b.items.includes(equipId))
          stageRows.push({heroId:p.id,equipId,opener:true});
      }
    }
    rows.unshift(...stageRows);
    // Spend components on the final build first. Only use already completed
    // opener items on a confirmed holder who stays on the board.
    if(quest?.remix&&quest.early&&!quest.ready){
      for(const [heroId,equipId,name] of [['2551','2013','海妖之怒'],['2551','2041','水银'],
        ['1550','2028','石像鬼石板甲'],['1550','2018','冕卫']]){
        if(i[equipId]?.name===name&&b.items.includes(equipId)&&deployed.some(p=>p[0]===heroId)&&!rows.some(e=>e.equipId===equipId))
          rows.push({heroId,equipId,opener:true});
      }
    }
    const {ready:assigned,pending,parts}=E.allocateGear(rows,b.items,i);
    const temporary=deployed.filter(p=>!members.some(u=>u.heroId===p[0])).sort((p,q)=>q[2]-p[2]);
    const slots=new Map();
    for(const g of assigned){
      const owner=h[g.heroId].name,ready=deployed.some(p=>p[0]===g.heroId),incoming=g.heroId===transfer?.add;
      const role=members.find(u=>u.heroId===g.heroId)?.position?.split(',')[0];
      const available=temporary.filter(p=>(slots.get(p[0])||0)<3);
      if(g.holder)g.temp=g.holder;
      else if(!b.units.includes(g.heroId)&&g.heroId!==transfer?.remove){
        const holders=quest?.remix?g.equipId==='2010'?['2551','1562']:g.heroId==='5567'?['1562','2551']:[]:[];
        const fit=holders.map(id=>available.find(p=>p[0]===id)).find(Boolean)||available.find(p=>db.heroStats?.[p[0]]?.recommendedEquips?.some(e=>e.equipId===g.equipId))||
          available.find(p=>role&&review?.build?.some(u=>u.heroBaseId===p[0]&&u.position?.split(',')[0]===role));
        if(fit)g.temp=fit[0];
      }
      g.receiver=ready||incoming?g.heroId:g.temp;
      if(g.receiver&&(slots.get(g.receiver)||0)>=3){g.receiver=null;g.temp=null;}
      if(g.receiver)slots.set(g.receiver,(slots.get(g.receiver)||0)+1);
      g.mode=!g.receiver?'先留':g.opener?'过渡':ready?'直接给':incoming?'上场后':'代拿';
      const recipe=g.recipe?g.recipe.map(id=>i[id]?.name||id).join(' + ')+' → ':'';
      g.tip=recipe+i[g.equipId].name+' · '+(g.temp?h[g.temp].name+'代拿，能卸下时转给'+owner:
        !g.receiver?'先留给'+owner+'，核对上场和装备栏后再给':ready?'给'+owner:owner+'上场后再给');
    }
    assigned.sort((a,b)=>Number(!!b.receiver)-Number(!!a.receiver));
    const wants=new Map();
    for(const {heroId,equipId,recipe,need,partner} of pending){
      if(!recipe.every(id=>i[id])||!h[heroId])continue;
      const now=!!need;
      const score=Number(now)*10+Number(ordered[0]?.heroId===heroId)*4+Number(b.units.includes(heroId));
      for(const id of now?[need]:recipe){
        if(!wants.has(id)||wants.get(id).score<score)wants.set(id,{id,heroId,equipId,now,partner,score});
      }
    }
    const draft=[...wants.values()].sort((a,b)=>b.score-a.score).slice(0,3);
    const [first,alt]=draft;
    const advice=b.draft&&first?{
      why:first.now?'已有'+i[first.partner].name+'，拿'+i[first.id].name+'就能合'+i[first.equipId].name+'给'+h[first.heroId].name+'。':
        '为'+h[first.heroId].name+'做'+i[first.equipId].name+'，先拿'+i[first.id].name+'，还要补另一件散件。',
      compare:alt?'没拿到就选'+i[alt.id].name+(alt.now?'，能合':'，为')+i[alt.equipId].name+(alt.now?'。':'留材料。'):''
    }:null;
    return {assigned:assigned.slice(0,3),matches:assigned.concat(parts),draft,advice};
  }
  // Sample five slots without replacement within a shop. Only bought copies
  // remain withdrawn on the next roll. Same inputs give a stable estimate.
  const runs=2048,simCache=new Map();
  function finishChance(tier,price,left,pool,need,budget){
    if(![tier,price,left,pool,need,budget].every(Number.isInteger)||budget>200||price<1||pool<left||need<1)return null;
    if(!tier||left<need||budget<2*Math.ceil(need/5)+price*need)return 0;
    const key=[tier,price,left,pool,need,budget].join('/');
    if(simCache.has(key))return simCache.get(key);
    let seed=0x5d19241,won=0;
    function random(){
      seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;
      return (seed>>>0)/4294967296;
    }
    for(let i=0;i<runs;i++){
      let gold=budget,bought=0;
      while(gold>=2+price*(need-bought)){
        gold-=2;
        let available=pool-bought;
        for(let j=0;j<5 && available>0;j++){
          if(random()*100>=tier)continue;
          if(random()*available<left-bought){
            bought++;gold-=price;
            if(bought===need)break;
          }
          available--;
        }
        if(bought===need){won++;break;}
      }
    }
    // Zero successes out of a finite sample do not imply impossibility.
    const result=won===0?'<0.2':Math.round(won*1000/runs)/10;
    if(simCache.size>=96)simCache.delete(simCache.keys().next().value);
    simCache.set(key,result);
    return result;
  }
  function odds(db,b,id,have,need,rolls,budget=null){
    const level=b.economy.level,price=index(db).h[id]?.price;
    const rates=E.shopRates(db,level),higher=E.shopRates(db,level+1);
    if(!rates||!(price>=1&&price<=5)||b.tasks[id]&&!b.tasks[id].ready)return null;
    const table=Rules.shop(db),per=table.copies[price-1],size=table.types[price-1];
    const rivals=b.rivals.filter(x=>x&&E.age(b.round,x.observed)<7);
    const others=rivals.reduce((n,x)=>n+E.scoutedCopies(x,id),0);
    const left=Math.max(0,per-have-others);
    const pool=Math.max(1,(size+db.heroes.filter(h=>h.price===price&&h.unlock&&b.tasks[h.id]?.ready).length)*per-have-others);
    const chance=(tier,k)=>tier/100*Math.max(0,left-k)/Math.max(1,pool-k);
    const p=chance(rates[price-1],0);
    const next=higher?chance(higher[price-1],0):null;
    const hit=(rate,n)=>{
      if(rate==null||n==null)return null;
      const x=(1-(1-rate)**(5*n))*100;
      return x>0&&x<.1?'<0.1':Math.round(x*10)/10;
    };
    let cost=0;
    for(let k=0;k<need;k++){
      const draw=chance(rates[price-1],k);
      if(!draw){cost=null;break;}
      cost+=2/(1-(1-draw)**5)+price;
    }
    const finish=budget==null?null:finishChance(rates[price-1],price,left,pool,need,budget);
    return {source:table.source,one:hit(p,1),next:hit(next,1),hit:hit(p,rolls),cost:cost==null?null:Math.round(cost),others,finish};
  }
  // An estimate for the chosen search must end at that search's actual
  // stop, including an earlier stop selected by the coach. The same pool
  // can be reused without changing the estimated odds of a single roll.
  function withRollBudget(db,b,money,tempo){
    const roll=tempo.roll||tempo.compare?.roll;
    const target=money.tracks.find(t=>t.id===roll?.id);
    if(!target||target.unknown)return money;
    const rolls=tempo.roll?.max||0;
    // For a pair we know that the stop reserves exactly one purchase. For
    // a longer chase the one-card stop does not price the rest of the copies.
    const budget=target.need===1?2*rolls+target.price:null;
    const estimate=rolls>0?odds(db,b,target.id,target.have,target.need,rolls,budget):null;
    const calc=estimate||target.calc&&{...target.calc,hit:null,finish:null};
    const first={...target,rolls,calc};
    return {...money,tracks:[first,...money.tracks.filter(t=>t!==target)]};
  }
  function chase(db,b,r,route,history){
    const {gold,hp,level}=b.economy,roster=E.playable(r.c),tracks=[];
    const prev=history.findLast(t=>t.round!==b.round);
    const pressure=E.damage(b.round,hp,prev)>=12;
    for(const h of roster){
      const id=h.heroId,card=route.plan?.byId.get(id);
      if(!E.core(h)&&h.heroStarNum!==3&&!E.mergeInfo(b,id)&&
        ![route.plan?.lead,route.plan?.front,route.plan?.support].includes(h))continue;
      const goal=h.heroStarNum===3&&!(card?.contested??(r.pressure>=1.5&&h.isCarry))?9:3;
      const copiesSeen=b.pieces.filter(p=>p[0]===id&&trusted(p,b)).reduce((sum,p)=>sum+copies(p),0);
      const have=Math.max(copiesSeen,Number(b.units.includes(id)));
      if(have>=goal)continue;
      const need=goal-have;
      const rolls=Number.isInteger(gold)?Math.max(0,Math.floor((gold-route.floor-h.price)/2)):null;
      const calc=odds(db,b,id,have,need,rolls);
      const uncertain=b.pieces.some(p=>p[0]===id&&!trusted(p,b))||have>0&&!copiesSeen;
      const unknown=uncertain||b.pieces.some(p=>!trusted(p,b));
      const info=E.mergeInfo(b,id),merge=info?.merge||0;
      tracks.push({id,have,need,unknown,goal,price:h.price,rolls,calc,locked:b.tasks[id]&&!b.tasks[id].ready,
        merge,...info,uncertain,limit:card?.limit,score:card?.score??(Number(!!h.isCarry)*4+Number(goal===9)*2+
          Number(have>0)+Number(id===route.focus)*6+Number(!!merge)*(hp!=null&&hp<=35?15:3))});
    }
    tracks.sort((a,c)=>Number(!!a.locked)-Number(!!c.locked)||Number(a.uncertain)-Number(c.uncertain)||
      Number(level>=route.target&&a.price+2>level)-Number(level>=route.target&&c.price+2>level)||c.score-a.score);
    const target=tracks[0];
    if(target?.calc&&!target.unknown&&Number.isInteger(gold)&&Number.isInteger(route.floor)){
      target.calc=odds(db,b,target.id,target.have,target.need,target.rolls,Math.max(0,gold-route.floor));
    }
    const losses=[];
    const rounds=[...history.filter(t=>t.round!==b.round),{round:b.round,hp}];
    for(let i=1;i<rounds.length;i++){
      const last=rounds[i-1],now=rounds[i];
      const loss=E.damage(now.round,now.hp,last);
      if(loss>0)losses.push(loss);
    }
    const danger=hp>0&&losses.length?Math.ceil(hp*losses.length/losses.reduce((a,b)=>a+b,0)):null;
    return {tracks:tracks.slice(0,3),danger,pressure};
  }

function positioning(db,b,r,review,swap){
    const {h}=index(db),team=E.playable(r.c),known=b.pieces.filter(p=>p[1]==null&&trusted(p,b)).map(p=>p[0]);
    if(swap){
      if(swap.off&&known.includes(swap.off))known.splice(known.indexOf(swap.off),1);
      known.push(swap.id);
    }
    const side=b.rivals.filter(t=>t?.side&&E.age(b.round,t.observed)<4).reduce((sum,t)=>sum+t.side,0);
    const current=review?.personal&&review.carry?review.build.find(p=>p.heroBaseId===review.carry):null;
    const carry=current?{heroId:current.heroBaseId,position:current.position}:team.find(u=>u.isCarry),col=Number(carry?.position?.split(',')[1]);
    const reflect=!!(side&&col&&Math.sign(col-4)===Math.sign(side));
    const positions=[];
    for(const id of known){
      const reference=review?.build?.find(u=>u.heroBaseId===id);
      const p=(review?.personal&&reference)||team.find(u=>u.heroId===id)||reference;
      if(!h[id]||!p?.position)continue;
      const [row,x]=p.position.split(',').map(Number);
      if(!(row>=1&&row<=4&&x>=1&&x<=7))continue;
      let column=reflect?8-x:x;
      if(positions.some(u=>u.row===row&&u.col===column)){
        const near=[1,2,3,4,5,6,7].filter(c=>!positions.some(u=>u.row===row&&u.col===c));
        if(!near.length)continue;
        column=near.sort((a,b)=>Math.abs(a-column)-Math.abs(b-column))[0];
      }
      positions.push({id,row,col:column,carry:id===carry?.heroId});
    }
    const note=side?'已侦察主力偏'+(side>0?'右':'左')+'，后排可试'+(side>0?'左':'右')+'侧':'按已识别上场弈子排位';
    return {positions,note,side};
  }
  function scout(db,f,round){
    const units=E.unique((f.units||[]).filter(id=>index(db).h[id]));
    const r=E.rank(db,{...f,units,shop:[],items:[],traits:f.traits||{}})[0];
    if(!r||!(r.matched.length>=2||r.matched.length&&r.overlap.length||r.overlap.length>=2))return null;
    const carry=E.playable(r.c).find(u=>u.isCarry)?.heroId;
    const own={units,pieces:E.readPieces(db,f.pieces)};
    const seen={},verified=own.pieces.filter(p=>E.verifiedStar(p,own));
    for(const [id,,star] of verified)seen[id]=(seen[id]||0)+3**(star-1);
    const field=own.pieces.filter(p=>p[1]==null),known=verified.filter(p=>p[1]==null);
    const x=known.find(p=>p[0]===carry)?.[3];
    return {id:r.c.compId,units,observed:round,inferred:true,method:'画面推测',copies:seen,
      field:field.length,known:known.length,strong:known.filter(p=>p[2]>=2).length,side:x>550?1:x<450?-1:0};
  }
  function reroll(picks){
    if(picks.length!==3||picks[0].score>=33)return null;
    const last=picks.at(-1);
    return last.score<13&&picks[0].score<25?last.i:null;
  }
  // A published diagram can explain the roles of cards we actually hold.
  // It is not a statistical stage, a recruit list or permission to swap.
  function openingHint(db,b,r){
    const {c}=r,level=b.economy.level;
    if(!c.opening?.length||c.opening.length!==level||b.economy.levelHeld||r.required?.length||
      c.conditions?.some(t=>!b.augments?.includes(String(t.value))))return '';
    const {h}=index(db),plan=E.openingPlan(db,c,h);
    if(!plan||plan.ids.some(id=>b.tasks[id]?.blocked||(b.tasks[id]||h[id].unlock)&&!b.tasks[id]?.ready))return '';
    const pieces=b.pieces.filter(p=>plan.ids.includes(p[0])&&trusted(p,b));
    const held=E.unique(pieces.map(p=>p[0]));
    if(held.length<2||!pieces.some(p=>p[1]==null))return '';
    const role=(keep,tip)=>{
      const names=held.filter(id=>plan.retained.includes(id)===keep).map(id=>h[id].name);
      return names.length?names.join('、')+tip:'';
    };
    const roles=[role(true,'也在成型阵容里'),role(false,'只作前期过渡')].filter(Boolean);
    return 'DataTFT '+level+' 人口参考 · 已有的'+roles.join('，')+'。';
  }
  // Prefer a named task helper only if it belongs to the selected team or
  // current build. Never add a new recruit by matching arbitrary guide text.
  function transitionPlan(db,b,r,review,quest,recruits,route){
    const {h}=index(db),level=b.economy.level,team=E.playable(r.c);
    const carry=team.find(u=>u.isCarry)||team[0],gate=b.tasks[carry.heroId];
    const ready=id=>h[id]&&(!b.tasks[id]||b.tasks[id].ready);
    const held=id=>b.units.includes(id),names=ids=>ids.map(id=>h[id].name).join('、');
    const pending=quest&&!quest.ready;
    let ids=[],source='';
    if((quest?.remix||quest?.dynamic)&&level){
      ids=quest.display;
      source=quest.phase;
    }else if(pending&&level){
      const [elise,annie,illaoi,braum,mel,qiyana,,bard]=quest.ids;
      const ziggs=h['1563']?.name==='吉格斯'&&!held(mel)?'1563':mel;
      ids=level>=8?quest.ids.slice(0,level):[elise,annie,illaoi,qiyana,braum,ziggs,bard].slice(0,level);
      source='解锁方案';
    }else if(review&&!quest){
      ids=review.ids;
      source=review.personal?review.phase+'棋盘':review.sample?review.sample+' 局样本':'对局样本';
    }else if(level&&!quest?.ready){
      // No same-level sample. Keep the observed board, then fill open slots
      // from attainable team members. This estimate never authorizes a buy.
      const field=b.pieces.filter(p=>p[1]==null&&trusted(p,b)).map(p=>p[0]);
      const bench=team.filter(u=>held(u.heroId)).map(u=>u.heroId);
      const cheap=team.filter(u=>u.price<=Math.max(1,level-3)&&ready(u.heroId))
        .sort((a,c)=>a.price-c.price).map(u=>u.heroId);
      ids=E.unique([...field,...bench,...cheap]).filter(ready).slice(0,level);
      source='本地推算';
    }
    const missing=ids.filter(id=>!held(id));
    const helpers=(gate?.helpers||[]).filter(ready);
    const allowed=recruits.filter(u=>ready(u.heroId)&&(!pending||quest.recruit.includes(u.heroId)));
    const priority=u=>helpers.includes(u.heroId)?20:review?.personal&&review.carry===u.heroId?10:
      (u.isCarry&&(!level||level>=route.target)?3:missing.includes(u.heroId)?2:u.role==='升星'?1:0)+
      (route.plan?.byId.get(u.heroId)?.score||0)*.2;
    // When the final board is still several levels away, prefer the current
    // transition and inexpensive upgrades. This ranking never grants a buy.
    const building=level&&level+1<route.target&&!quest;
    const rates=building&&E.shopRates(db,level);
    const tier=u=>!building?0:helpers.includes(u.heroId)?3:
      review?.ids.includes(u.heroId)||u.role==='升星'?2:missing.includes(u.heroId)?1:0;
    const find=allowed.filter(u=>!b.shop.includes(u.heroId)&&(!rates||rates[u.price-1]>0))
      .sort((a,c)=>E.mergePriority(c)-E.mergePriority(a)||tier(c)-tier(a)||
        (building&&!tier(a)?a.price-c.price:0)||priority(c)-priority(a)).slice(0,3).map(u=>u.heroId);
    const replace=team.filter(u=>E.core(u)&&h[u.heroId]&&!ids.includes(u.heroId)&&!b.tasks[u.heroId]?.blocked)
      .sort((a,c)=>Number(!!c.isCarry)-Number(!!a.isCarry)).map(u=>u.heroId).slice(0,2);
    let swap='',returnTo=null;
    if(quest?.remix||quest?.dynamic)swap='';
    else if(pending)swap='确认史密奇解锁后，按星级和装备逐个换回成型牌';
    else if(gate?.conflict)swap=gate.note;
    else if(gate?.blocked)swap='主力形态互斥，先核对备选阵容';
    else if(quest?.ready)swap=quest.transfer?.step||quest.step;
    else if(review?.personal&&review.nextIds.length){
      const ids=review.nextIds.slice(0,3);
      const when='到 '+review.nextLevel+' 级且确认来牌后';
      returnTo={ids,when,cue:review.nextLevel+' 级转'+review.nextPhase};
      swap=when+'，优先补 '+names(ids)+'，接装人到场再换';
    }else if(replace.length&&!review?.personal){
      const locked=replace.some(id=>!ready(id)),later=level&&level<route.target;
      const when=locked?'确认解锁并拿到牌后':later?'到 '+route.target+' 级且拿到牌后':'拿到牌并核对星级后';
      returnTo={ids:replace,when,cue:locked?'解锁到手':later?route.target+' 级到手':'核对星级'};
      swap=when+'，优先补 '+names(replace);
    }else if(missing.length&&level&&level<route.target)swap='升到 '+(level+1)+' 级后，按新人口重排';
    const temporary=ids.length?level+' 级'+(review?.personal?source:source==='本地推算'?'留牌参考':'过渡')+' · '+names(ids):'';
    const opening=!review&&!quest?openingHint(db,b,r):'';
    return {ids,source,missing,find,temporary,opening,swap,returnTo,phase:review?.phase,carry:review?.carry,note:review?.note};
  }
  // A projection prices exactly one visible card. The actual state, the
  // interest line and the level are unchanged until the next full reading.
  function levelBudget(e,route,purchase){
    const {cost,target}=route;
    // Below the cap at most 9 gold is spendable in any one bracket. A
    // larger purchase only becomes possible once the final reserve is met.
    const floor=route.floor==null?null:Math.max(route.funds?.protect||0,route.levelReserve??
      (cost>=10?(e.hp!=null&&e.hp<=35?Math.min(10,route.funds?.cap??50):route.funds?.cap??50):route.floor));
    const balance=purchase?.left??e.gold;
    if(!e.level||e.level>=target||cost==null||floor==null||balance==null)return null;
    return {level:e.level+1,cost,floor,threshold:cost+floor,gap:Math.max(0,cost+floor-balance),left:balance-cost,afterBuy:!!purchase};
  }
  // The preferred shop level still determines when a roll is legal. Price
  // one additional occupied slot independently, without changing that level.
  function comparePlans(b,route,tempo,fill,name){
    const {gold,level,hp}=b.economy,{funds,situation,plan}=route;
    if(!fill||level<route.target||!Number.isInteger(gold)||!Number.isInteger(hp)||b.economy.levelHeld||
      !plan?.nextLevel||funds?.checking||funds?.protect>gold||tempo.hold||tempo.roll?.stopped||
      route.levelReserve!=null||route.cost==null||!T.turn(b.round)||b.shopComplete===false)return tempo;
    const up=levelBudget(b.economy,{...route,target:plan.nextLevel});
    if(!up||up.left<0||funds?.protect&&up.left<funds.protect)return tempo;
    const {roll}=tempo,options=[{key:'hold',cost:0,left:gold},
      {key:'level',id:fill.id,level:up.level,cost:up.cost,left:up.left,now:up.gap===0,gap:up.gap,floor:up.floor}];
    if(roll?.max)options.push({key:'roll',id:roll.id,star:roll.star,max:roll.max,cost:gold-roll.keep,left:roll.keep,...(tempo.stabilize?{stabilize:true}:{})});
    const chosen=Strategy.choosePlan(b.goal,situation.danger,options);
    const compare={options,chosen,fill,upgrade:up,roll};
    const step='升 '+up.level+' 级',benefit='补'+name(fill.id)+'，'+fill.reason;
    const saving=step+'留 '+up.floor+' 金还差 '+up.gap+' 金';
    if(chosen==='roll'){
      const gap=Math.max(0,up.threshold-roll.keep);
      return {...tempo,compare,alternative:'空刷后'+step+'留 '+up.floor+' 金'+(gap?'还差 '+gap+' 金':'仍够')+'，能'+benefit};
    }
    if(chosen==='hold')return {
      compare,upgrade:up,fill,action:'这轮先不 D，'+saving,budget:'备战席已有'+name(fill.id)+'，升后可'+fill.reason,
      next:'新一轮核对经验、余额和补位，掉血或来牌就重算',
      alternative:roll?.max?'放弃这轮找'+name(roll.id)+'，保留 '+(gold-roll.keep)+' 金刷新预算':'继续用当前阵容过渡'
    };
    const loss=E.shopCost(gold,up.cost,funds)?.loss;
    return {compare,upgrade:up,fill,action:'花 '+up.cost+' 金'+step+'，留 '+up.left+' 金',
      budget:'升后'+benefit+'，'+(loss?'少 '+loss+' 金利息':'利息不变'),next:'读到新等级和空位后再上场',
      alternative:roll?.max?'先 D 一次可能空刷，再升只剩 '+(up.left-2)+' 金':'先不花钱可保留 '+gold+' 金，暂时开不出这档羁绊'};
  }
  // Export only priced alternatives. The formation, if present, is a
  // verified stage, never a free-form lineup or an instruction to deploy.
  function planChoices(db,{b,r,play,route,quest,swap}){
    const {tempo,timing}=play,c=tempo.compare,e=b.economy;
    if(!c||!Rules.supportsPlans(db)||!b.shopComplete||e.levelHeld||!Number.isInteger(e.timer)||e.timer<9||e.timer>90||
      !(e.hp>=1&&e.hp<=100)||b.combat||b.rolling||b.draft||b.choices?.some(Boolean)||
      b.funds.checking||r.offer||quest||swap||play.transfer||play.sell||play.equip||
      play.immediate!==tempo.action&&play.immediate!==tempo.focus||timing.hold||timing.rush||
      !r.c.imported&&String(r.c.compId).startsWith('mine-'))return;
    const field=b.pieces.filter(p=>p[1]==null);
    if(field.length!==e.level||new Set(field.map(p=>p[0])).size!==e.level||
      b.pieces.length-field.length>9||b.pieces.some(p=>!trusted(p,b))||
      b.units.some(id=>!b.pieces.some(p=>p[0]===id))||
      b.shop.some(id=>id&&(E.mergeInfo(b,id)||E.playable(r.c).some(u=>u.heroId===id))))return;
    if(!c.options.some(o=>o.key==='level'&&o.now||o.key==='roll'&&o.max>0))return;
    return {chosen:c.chosen,options:c.options,
      ...(route.fillFormation&&!timing.fill_formation?{fill_formation:route.fillFormation}:{})};
  }

  // Rig has validated a single option on this immutable snapshot. Build the
  // corresponding local display from our own costs, names and bench slot.
  // Never change the request, its original recommendation, or the lock.
  function selectPlan(db,turn,action,title){
    const {b,play,route}=turn,{compare:c}=play.tempo;
    if(!c||!c.options.some(o=>o.key===action))return;
    const {gold}=b.economy,{fill,upgrade:up}=c,{h}=index(db);
    if(!planChoices(db,turn))return;
    const compare={...c,chosen:action},base={compare};
    const timing={id:'',max:0,keep:0,level:false};
    let tempo;
    if(action==='hold'&&title==='先留钱，不刷新'){
      tempo={...base,hold:true,action:'先留钱，不刷新',budget:'保留 '+gold+' 金，暂不升人口',
        next:'来牌、经验或血量变化后重算',alternative:'这轮维持现阵，暂不补'+h[fill.id].name};
      timing.hold=true;
    }else if(action==='level'&&!up.gap&&title==='升到 '+up.level+' 级 · 约 '+up.cost+' 金'){
      const loss=E.shopCost(gold,up.cost,b.funds)?.loss;
      tempo={...base,upgrade:up,fill,action:'花 '+up.cost+' 金升 '+up.level+' 级，留 '+up.left+' 金',
        budget:'升后补'+h[fill.id].name+'，'+fill.reason+'，'+(loss?'少 '+loss+' 金利息':'利息不变'),
        next:'读到新等级和空位后再上场',alternative:'先开羁绊，这轮不再追加刷新预算'};
      timing.level=true;timing.fill=fill.id;
      if(route.fillFormation)timing.fill_formation=route.fillFormation;
    }else if(action==='roll'){
      const roll=checkedRoll(db,b,c.roll,title);
      if(!roll||!c.window||roll.keep<c.window.keep||b.shop.includes(roll.id))return;
      const {id,max,keep}=roll,stabilize=!!c.options.find(o=>o.key==='roll').stabilize;
      const focus='D '+max+' 次内找'+h[id].name+'，'+keep+' 金停';
      const gap=Math.max(0,up.threshold-keep);
      tempo={...base,roll,stabilize,focus,action:focus,window:{...c.window,keep},
        budget:'到 '+keep+' 金停，'+roll.stop,next:'目标来牌或到停手线就停，重新核对购买预算',
        alternative:'空刷后再升 '+up.level+' 级，留 '+up.floor+' 金'+(gap?'还差 '+gap+' 金':'仍够')};
      Object.assign(timing,{id,max,keep,...(stabilize?{stabilize:true}:{}),
        ...(roll.pairReserve?{pair_reserve:roll.pairReserve}:{})});
    }else return;
    tempo.why=[route.situation.summary,tempo.alternative].filter(Boolean).join(' · ');
    const next={...play,tempo,timing,money:withRollBudget(db,b,play.money,tempo),
      immediate:tempo.action,adjustment:tempo.why};
    return {...turn,play:next,route:{...route,next:tempo.action},primary:tempo.action,
      economy:[tempo.action,tempo.budget].join('。')};
  }
  function nextCheckpoint(b,tempo,route,name){
    const {level,gold,hp}=b.economy,info=route.situation;
    const due=b.priorTurns?.findLast(t=>t.at===b.round&&t.goal>=level&&t.round!==b.round&&E.age(b.round,t.round)<=3);
    if(due){
      const lost=due.streak>=2&&b.streak!=null&&info.streak<2;
      tempo.review='复核 '+due.round+' 的计划 · '+(level>=due.goal?'已到 '+due.goal+' 级':
        lost?'连胜已断，重算预算':due.fill&&due.fill!==tempo.fill?.id?'补位已变，重新评估':
        tempo.upgrade?.gap===0?'预算已够':tempo.bank?'先保投资':'仍需稳住经济');
    }
    if(!level||level>=route.target||level>=10||!Number.isInteger(gold)||tempo.roll?.max||tempo.roll?.stopped||
      tempo.upgrade?.gap===0||info.low||tempo.bank||tempo.guarding||route.levelReserve!=null)return;
    const round=T.checkpoint(b.round);
    if(!round)return;
    const floor=Math.max(route.funds?.protect||0,Math.min(20,Math.floor(gold/10)*10));
    const funded=route.cost!=null&&gold>=route.cost+floor;
    const mode=info.losing&&route.funds?.cap!==0||route.cost!=null&&!funded?'wait':tempo.fill&&funded&&
      hp!=null&&(info.tempo||info.danger)?'push':'check';
    const next=level+1,who=tempo.fill?name(tempo.fill.id):'';
    tempo.checkpoint={round,level:next,mode};
    const reason=info.losing&&route.funds?.cap!==0?(gold<10?'连败先攒到 10 金':'连败先保利息'):info.tempo?'保连胜':info.danger?'稳血':route.funds?.cap===0?'看场面强度':'看补位与利息';
    tempo.next=round+' '+(mode==='wait'?'暂缓升 '+next+'，'+(info.losing?reason:'等经验和余额再算'):
      mode==='push'?'守住 '+floor+' 金就升 '+next+' 补'+who+'，'+reason:
      '复核升 '+next+(who?' 补'+who:'，有补位再升')+'，'+(route.cost==null?'先核对经验':reason));
  }
  // Spending one ordinary interest tier is only defensible when the next
  // copy immediately upgrades a unit on the field. Never lower route.floor:
  // other purchases, the level option and future shops still use that floor.
  function fieldPair(db,b,r,carry,track){
    const {gold,hp,level,levelHeld,timer}=b.economy;
    if(!track||track.merge!==2||track.have!==2||track.need!==1||track.unknown||track.locked||
      !Rules.supportsPlans(db)||!T.turn(b.round)||b.shopComplete!==true||b.previewOnly||b.traitFocus||
      ![gold,hp,level,timer].every(Number.isInteger)||hp<1||hp>35||gold<10||gold>=20||
      timer<9||timer>90||levelHeld||level<track.price+2||level>10||
      b.funds?.protect!==0||b.funds.checking||!(b.funds.cap>0)||b.investmentGroup||
      Rules.pairRisk(db,b.augments)||Rules.pairRisk(db,b.uncertainHex?.flat())||
      !r.c.imported&&String(r.c.compId).startsWith('mine-'))return;
    const team=E.playable(r.c),main=team.filter(h=>h.isCarry),{h}=index(db);
    if((r.c.imported?team[0]?.heroId!==carry.heroId:main.length!==1||main[0].heroId!==carry.heroId)||
      ![carry,track].every(c=>Number.isInteger(c.price)&&c.price>0&&c.price<=5&&h[c.heroId||c.id]?.price===c.price)||
      b.shop.length>5||b.shop.some(id=>id&&(!h[id]||E.mergeInfo(b,id)||team.some(u=>u.heroId===id))))return;
    const field=b.pieces.filter(p=>p[1]==null);
    const pair=b.pieces.filter(p=>p[0]===track.id);
    if(field.length!==level||new Set(field.map(p=>p[0])).size!==level||b.pieces.length>level+9||
      b.units.some(id=>!b.pieces.some(p=>p[0]===id))||b.pieces.some(p=>!h[p[0]]||!trusted(p,b))||
      pair.length!==2||pair.some(p=>p[2]!==1)||!pair.some(p=>p[1]!=null)||!pair.some(p=>p[1]==null))return;
    return carry.heroId;
  }
  function modifiers(funds){
    if(!funds)return [];
    return [funds.cap===0&&'本局不计利息',funds.xpPerBuy&&funds.xpPerBuy!==4&&'每次买 '+funds.xpPerBuy+' 经验',
      funds.xpPrice&&funds.xpPrice!==4&&'每次花 '+funds.xpPrice+' 金'].filter(Boolean);
  }
  function operatingAdvice(b,route,gate,quest,track,offer,stopAt,pairReserve){
    const {level,gold,hp}=b.economy,{floor,cost,target}=route;
    const low=hp!=null&&hp<=35,blocked=gate&&!gate.ready||quest&&!quest.ready;
    const purchase=offer?.budget,up=levelBudget(b.economy,route,purchase);
    const info=route.situation||{},funds=route.funds||{cap:50,protect:0};
    const saved=up&&!low?up.floor:floor;
    const reserve=saved?'留 '+saved+' 金':'';
    if(funds.checking)return {hold:true,action:'核对投资图标，先不花钱',budget:'等下一帧确认已选强化',next:'读清后重新计算预算'};
    if(funds.protect>gold&&Number.isInteger(gold)){
      const count=T.reward(gold,funds.protect);
      return {bank:funds.protect,hold:true,action:funds.name+' · 存到 '+funds.protect+' 金',
        budget:'还差 '+(funds.protect-gold)+' 金，'+(count?'按当前余额进入下回合可得 '+count+' 次永久刷新':'到 60 金才有第一档投资奖励'),
        next:'暂不买牌、升级或付费刷新，攒到 '+funds.protect+' 金再算可用预算'};
    }
    if(!level||gold==null){
      const missing=!level?'等级':'金币';
      return {action:'先核对'+missing+'，暂不 D',budget:missing+'未读清，暂不安排升级或刷新',next:'补齐读数后重算预算'};
    }
    if(quest?.met&&!quest.ready)return {action:quest.step,budget:'先不 D，保留任务牌打完这轮',next:'结算后确认史密奇是否解锁'};
    if(offer&&!purchase)return {action:offer.focus,budget:offer.detail,next:'核对余额和新商店后再决定'};
    if(purchase){
      const card=offer.targets[0];
      const next=card.mergePending?'买后核对'+card.heroName+'的最终星级和余额':card.merge?'买后核对'+card.heroName+'是否已合 '+card.merge+' 星':'买后复核持有与余额，再决定是否刷新';
      const gap=!low&&up?(up.gap?'升 '+up.level+' 级'+reserve+'还差 '+up.gap+' 金':'升 '+up.level+' 级后还剩 '+up.left+' 金'):'';
      return {action:card.mergePending?'可合星，暂不 D':card.merge?'先合 '+card.merge+' 星，暂不 D':'先看本店，暂不 D',
        budget:offer.detail+gap,next,upgrade:low?null:up,purchase};
    }
    if(b.shopComplete===false)return {hold:true,unclear:true,action:'商店没看清，先别 D',
      budget:'留住买牌钱，等五格确认',next:'读清来牌和金币后再算'};
    if(Number.isInteger(b.economy.timer)&&b.economy.timer<5)return {hold:true,late:true,action:'快开战了，先别 D',
      budget:'保留当前阵容和金币',next:'下轮再算升级和搜牌'};
    const canSeek=track&&!blocked&&!track.locked&&!track.uncertain&&track.price>0&&track.price<=5&&
      track.calc?.one!==0&&(!low||track.have<3||track.merge)&&!b.shop?.includes(track.id);
    // Only a confirmed pair can justify rolling below the preferred level.
    const early=(low||info.danger||route.plan?.loss>=12&&level===target-1)&&track?.merge===2&&level>=track.price+2;
    const fastFloor=Math.max(funds.protect,Math.min(20,Math.floor(gold/10)*10));
    const stabilize=early&&!low&&info.danger&&canSeek;
    const rush=route.fill&&!quest&&!route.levelReserve&&up&&level<target&&
      (info.tempo||info.danger)&&(!early||!canSeek)&&gold>=cost+fastFloor&&
      (info.danger||b.round!=='2-3')&&(low||up.gap>0);
    if(rush)return {rush:true,action:'提前升 '+up.level+' 级，补即战力',budget:'花 '+cost+' 金，升级后剩 '+(gold-cost)+' 金',
      upgrade:{...up,floor:fastFloor,threshold:cost+fastFloor,gap:0},next:'补完核对星级和局势，暂不 D'};
    if(funds.protect&&up&&up.left<funds.protect&&!(early&&canSeek)){
      const left=up.left>=0?'现在升 '+up.level+' 级只剩 '+up.left+' 金':'现在升 '+up.level+' 级要 '+cost+' 金';
      return {guarding:true,hold:true,upgrade:up,action:funds.name+' · 守住 '+funds.protect+' 金',
        budget:left+'，守住投资还差 '+(funds.protect-up.left)+' 金',
        next:gold>funds.protect?'只花超过 '+funds.protect+' 金的部分，目前最多可花 '+(gold-funds.protect)+' 金':
          '目前没有可花的余钱，等余额或经验变化再算'};
    }
    if(info.losing&&!quest&&funds.cap>0){
      const at=(Math.floor(gold/10)+1)*10;
      return {hold:true,saving:up&&at<=funds.cap&&at<up.threshold?at:undefined,upgrade:up&&up.gap>0?up:null,
        action:gold<10?'先存到 10 金':at<=funds.cap?'保利息，存到 '+at+' 金':'先留钱，不刷新',
        budget:gold<10?'再攒 '+(10-gold)+' 金到第一档利息':'血量还能承受，先看新商店，暂缓升级',
        next:'若一轮掉 12 血或场面落后，再考虑补强'};
    }
    const when=Math.max(target,(track?.price||0)+2);
    const reserveGold=(pairReserve?0:stabilize?fastFloor:floor)+Math.max(route.carryPrice||0,track?.price||0);
    const available=Math.max(0,Math.floor((gold-Math.max(reserveGold,stopAt??0))/2));
    const limit=stabilize||pairReserve?3:Math.min(track?.rolls||0,route.rolls||0);
    const rolls=canSeek&&(level>=when||early)?Math.min(low||early?3:5,track.limit||5,available,limit):0;
    if(rolls){
      // Keep the actual end balance, including odd gold and the short burst cap.
      // Repeated full reads during a burst must not move that stop lower.
      const keep=gold-2*rolls,stop=track.merge?'合 '+track.merge+' 星停':'来牌即停';
      const roll={id:track.id,max:rolls,keep,reserveGold,stop,star:track.merge||0,level};
      if(pairReserve&&keep<floor+reserveGold)roll.pairReserve=pairReserve;
      return {roll,stabilize,action:'最多 D '+rolls+' 次'+(low||stabilize?'稳血':''),budget:'到 '+keep+' 金停，'+stop,
        next:'目标来牌、换店或余额不足就停，按新局势重算'};
    }
    if(canSeek&&stopAt!=null&&gold<stopAt+2)return {action:'这轮停 D',budget:'已到本轮停手线',
      next:'这轮不再搜，只等自然来牌，下轮再算预算',
      roll:{id:track.id,max:0,level,stopped:true,keep:stopAt}};
    const pair=track?.merge===2&&!track.locked&&!track.uncertain&&E.mergeStar(b,track.id)===2;
    if(low){
      // Low HP alone is not evidence that the player holds a pair or can roll.
      const action=pair?'留住对子':info.known?'先调站位':'先核对棋盘';
      const budget=gold<2?'当前 '+gold+' 金，不够付费刷新':gold<funds.protect+2?'投资保底外的余钱不够刷新':
        pair?'先留买牌钱，暂缓升级':'还没确认能直接合星的目标，先留钱';
      const next=pair?'下轮核对来牌和余额，够买再合星':info.known?
        '看对手站位，避开集火，战后按掉血和新商店重算':'核对场上和备战席的弈子、星级，再判断补谁';
      // A one-card merge can be affordable even though searching for it
      // would consume the buy budget. This is a reason to hold, never a buy.
      if(pair&&canSeek&&gold<funds.protect+2+track.price)
        return {action:action+'，暂不 D',budget,next,hold:true,reservePair:track.id};
      return {action:action+'，暂不 D',budget,next};
    }
    if(level<target){
      const label='升 '+(level+1)+' 级',gap=up?.gap;
      const budget=cost==null?[reserve,'经验未读清，先不 D'].filter(Boolean).join('，'):
        label+'约 '+cost+' 金，'+(gap>0?(reserve?reserve+'还差 ':'还差 ')+gap+' 金':'升完剩 '+(gold-cost)+' 金');
      // Price the full upgrade separately. As XP arrives its cost changes,
      // so a distant reserve is not this turn's savings instruction.
      const saving=(Math.floor(gold/10)+1)*10;
      if(up&&saving<=funds.cap&&saving<up.threshold&&route.levelReserve==null){
        return {saving,action:'存到 '+saving+' 金，先不 D',upgrade:up,
          budget:'再存 '+(saving-gold)+' 金到下一档利息',next:'经验变化后重算'+label+'的费用'};
      }
      const roll=canSeek&&when===level+1?{id:track.id,max:0,level:when,keep:reserveGold,stop:'到级再看预算'}:null;
      return {action:gap===0?label+'，先不 D':'存钱'+label+'，先不 D',budget,upgrade:up,roll,
        next:gap===0?'升级后核对新人口和余额':'经验变化后重算'+label+'的费用'};
    }
    if(blocked)return {action:'留任务牌，暂不 D',budget:[reserve,'解锁前不单独搜主力'].filter(Boolean).join('，'),
      next:gate?.blocked?'核对可复用的备选阵容':'看任务栏是否明确解锁'};
    if(canSeek&&level>=when&&gold<reserveGold+2)return {action:'先留钱，不刷新',
      budget:'攒到 '+(reserveGold+2)+' 金再 D，留 '+reserveGold+' 金',next:'先核对新商店和星级',
      roll:{id:track.id,max:0,level:when,keep:reserveGold,stop:'等金币',threshold:reserveGold+2}};
    return {action:'先留钱，不刷新',budget:[reserve,pair?'留住已确认的对子':'等新商店再判断补谁'].filter(Boolean).join('，'),next:'核对主力星级和新商店'};
  }
  // Spend decisions are bound to the exact snapshot separately. This key only
  // determines when a new paid review is useful. Keep augment slots ordered.
  function reviewKey(c,goals,team){
    const sorted=xs=>[...xs].sort();
    const relevant=new Set([...team,...c.transition,...(c.smeech||[])]);
    const progress=goals.map(t=>[t.id,t.ready,t.blocked,t.fromPanel,t.reading?.stale,
      t.goldTarget&&!t.fromPanel&&t.value!=null?t.value>=t.goldTarget:t.value,t.target]);
    const plan=c.adapt;
    const direction=plan&&[plan.focus,plan.seek,plan.contested,sorted(plan.gear||[])];
    return JSON.stringify([c.version,c.round,c.goal,c.level,direction,c.streak,c.investment_group,c.scouts,c.hp==null?null:[c.hp<=35,Math.floor(c.hp/10)],
      c.lock,c.lineup,c.formation,c.candidates[0]?.id,c.swap,c.trait_plan?.tracked||false,sorted(c.units.filter(id=>relevant.has(id))),
      sorted(c.pieces.filter(([id])=>relevant.has(id))),sorted(c.augments),c.choices,c.deployment,progress]);
  }
  // Keep the review clock separate from action validity. A new turn, an
  // actionable card or the result of a play can interrupt a long hold.
  function reviewSignal(c,goals,team){
    const relevant=new Set([...team,...c.transition,...(c.smeech||[])]);
    const sorted=xs=>[...xs].sort();
    return JSON.stringify([c.version,c.round,c.goal,c.lock,c.lineup,c.formation,c.level,c.choices,c.streak,c.investment_group,c.scouts,sorted(c.augments),
      sorted(c.units.filter(id=>relevant.has(id))),sorted(c.pieces.filter(([id])=>relevant.has(id))),
      c.deployment,c.trait_plan?.tracked||false,goals.map(t=>[t.id,!!t.ready,!!t.blocked,!!t.met]),sorted(c.confirmed||[])]);
  }
  function reviewSchedule(turn,review,now){
    const {context:c,signal}=turn;
    const urgent=c.hp!=null&&c.hp<=35||c.adapt?.loss>=12;
    const acting=['buy','deploy','level','roll','augment'].includes(review?.action);
    const fallback=urgent?0:acting?1:turn.quest&&!turn.quest.ready?5:review?.action==='hold'?8:3;
    const suggested=review?.after;
    const seconds=Number.isInteger(suggested)&&suggested>=0&&suggested<=30?suggested:fallback;
    return {signal,hp:c.hp,until:now+1000*(urgent?Math.min(1,seconds):seconds)};
  }
  function reviewDelay(previous,turn,newCard,timer,now){
    if(!previous||previous.signal!==turn.signal||newCard)return 0;
    const hp=turn.context.hp;
    if(hp!=null&&previous.hp!=null&&hp<previous.hp&&(hp<=35||previous.hp-hp>=8))return 0;
    // Don't wait beyond the remaining preparation time. Never use the
    // countdown alone as a reason to call the provider again.
    const remaining=Number.isFinite(timer)&&timer>=0?Math.max(0,timer-3)*1000:Infinity;
    return Math.max(0,Math.min(previous.until-now,remaining));
  }
  // Pick only the rules that explain this turn. Their bodies live in the
  // native knowledge catalog. These keys grant no purchase or spend authority.
  function strategyKeys(b,r,play,blocked,route){
    if(b.choices.some(Boolean))return ['augment'];
    if(b.draft)return ['gear'];
    const {roll,upgrade,purchase}=play.tempo;
    const low=b.economy.hp!=null&&b.economy.hp<=35;
    const routeKey=route.focus?'chase':route.target===9?'nine':route.target===8&&route.carryPrice===4?'four':'';
    // A target's suggested front-row position alone says nothing about
    // the next opponent or current threats. Require a recent scouting read.
    const streak=Number.isInteger(b.streak)&&Math.abs(b.streak)<=30?b.streak:0;
    const front=play.layout.side&&play.layout.positions.some(p=>p.carry&&p.row<=2&&
      b.pieces.some(unit=>unit[0]===p.id&&unit[1]==null&&trusted(unit,b)));
    const cards=[blocked&&'unlock',purchase&&'shop',play.transfer&&'deploy',
      roll?.stopped&&'stop',low?'stabilize':play.money.pressure&&'pressure',
      streak<=-2&&'loss_streak',
      !low&&streak>=2&&upgrade&&!play.tempo.bank&&!play.tempo.guarding&&'win_streak',
      front&&!roll?.max&&'position',
      !purchase&&upgrade&&'level',roll?.max&&'roll',
      (roll?.star||E.hasMerge(r.offer?.targets[0]))&&'merge',r.pressure>=1.5&&'contest',
      !blocked&&!low&&!roll?.stopped&&routeKey,play.gear.assigned.length&&'gear',play.transition.temporary&&'transition'].filter(Boolean);
    return cards.length?cards.slice(0,3):['save'];
  }
  function plan(db,b,r,rows,review,route,picks,history,watch,quest,recruits,priorRoll,synergy){
    const {h,i}=index(db),name=id=>h[id]?.name||'';
    const urgent=E.unique([...E.playable(r.c).map(u=>u.heroId),review?.waitingCarry]).map(id=>b.tasks[id]).filter(t=>t&&!t.ready)
      .sort((a,c)=>Number(!!c.fromPanel)-Number(!!a.fromPanel)||Number(!!c.deadline)-Number(!!a.deadline));
    const protect=urgent.flatMap(t=>b.units.filter(id=>h[t.id]?.unlock?.includes(name(id))||
      h[id]?.traits.some(trait=>h[t.id]?.unlock?.includes(trait))));
    const choices=rows.slice(0,3);
    if(!b.lock)for(const row of choices.slice(1))protect.push(...row.matched.map(u=>u.heroId));
    if(quest)protect.push(...quest.keep);
    if(synergy?.goal&&synergy.best)protect.push(...synergy.best.adds);
    if(review?.personal&&review.priorCarry&&!review.carry)protect.push(review.priorCarry);
    const move=swaps(db,b,r,review,watch,protect);
    if(quest&&(quest.remix||!quest.ready||quest.transfer)){
      // Never dismantle the temporary board or sell a unit mid-transition.
      move.best=move.sale=null;
      for(const p of move.bench){
        if(quest.transfer?.add===p.id)p.flag='上场';
        else if(!quest.ready&&quest.keep.includes(p.id))p.flag='解锁';
        else if(p.flag==='上场'||p.flag==='可卖')p.flag='';
      }
    }
    const inactive=b.combat||b.rolling||b.draft||b.choices.some(Boolean);
    if(inactive){move.best=null;move.sale=null;move.bench=[];}
    const s=move.best,sale=move.sale;
    const transfer=inactive?null:quest?.transfer?{...quest.transfer}:(s?{add:s.id,remove:s.off||null,slot:s.slot,
      reason:s.reason,step:(s.off?'下'+name(s.off)+'，上':'有空位上')+name(s.id),
      detail:s.reason+'，先核对星级和装备'+(s.off?'，换下的牌留在备战席':'')+'。'}:null);
    if(transfer){
      const on=b.pieces.find(p=>p[1]!=null&&p[0]===transfer.add),off=b.pieces.find(p=>p[1]==null&&p[0]===transfer.remove);
      if(on){transfer.slot=on[1];transfer.star=on[2];}
      if(off)transfer.offStar=off[2];
    }
    const gear=equipment(db,b,r,review,transfer,quest);
    let money=chase(db,b,r,route,history);
    if(inactive)gear.assigned=[];
    const transition=transitionPlan(db,b,r,review,quest,recruits,route);
    const layout=positioning(db,b,r,review,s);
    const refresh=reroll(picks),pick=picks[0],g=gear.assigned[0];
    const draft=gear.draft.map(g=>i[g.id].name);
    const change=transfer?.step||'';
    const sell=sale?'备战席满，可卖 '+name(sale.id)+' · 先核对装备':'';
    const equip=g?.receiver?(g.type==='craft'?'先合 ':'')+i[g.equipId].name+(g.temp?' 给 '+name(g.temp)+' 代拿':g.mode==='上场后'?' 等 '+name(g.heroId)+' 上场再给':' 给 '+name(g.heroId)):'';

    const hex=pick?.score?'第 '+(pick.i+1)+' 项 · '+pick.name:'暂无明显偏好';
    const urgentTask=urgent.find(t=>t.fromPanel&&!t.reading?.stale||t.deadline)||
      urgent.find(t=>synergy?.hint&&t.id===synergy.goal&&!synergy.needLevel)||
      urgent.find(t=>t.min===b.economy.level+1||t.next?.includes('可补任务'));
    const mission=urgentTask?name(urgentTask.id)+' · '+(synergy?.hint&&urgentTask.id===synergy.goal&&synergy.hint||urgentTask.next||urgentTask.note):'';
    const carry=route.plan?.lead||E.playable(r.c).find(u=>u.isCarry)||E.playable(r.c)[0];
    const info=T.situation(E,b,r,history);
    const eligible=money.tracks.filter(u=>!u.locked&&!u.uncertain&&u.calc?.one!==0&&(!info.low||u.have<3||u.merge)&&
      (!E.benchFull(b)||u.merge));
    const seek=(info.danger&&eligible.find(u=>u.merge===2&&info.level>=u.price+2))||eligible[0];
    route.situation=info;
    delete route.fill;
    delete route.fillFormation;
    let opportunity=null;
    const timely=!Number.isInteger(b.economy.timer)||b.economy.timer>=5;
    if(!inactive&&!quest&&!transfer&&!r.offer&&info.level>0&&info.level<10&&timely&&
      info.known===info.level&&info.count===info.level){
      const after={...b,economy:{...b.economy,level:info.level+1}};
      const stage=E.transition(db,after,r);
      const candidates=swaps(db,after,r,stage,watch,protect);
      const next=info.level<route.target?candidates.best:candidates.breakpoint;
      if(next&&!next.off){
        if(stage?.planned&&stage.ids.includes(next.id)&&!review?.ids.includes(next.id)){
          route.fillFormation=stage.planned;
        }
        const cell=positioning(db,b,r,stage,next).positions.find(p=>p.id===next.id);
        const used=occupiedCells(b);
        const free=cell&&used.length===info.count&&!used.some(([a,c])=>a===cell.row&&c===cell.col);
        const fill={id:next.id,slot:next.slot,star:next.star,reason:next.reason,level:info.level+1,tier:next.tier,
          ...(free?{row:cell.row,col:cell.col}:{})};
        if(info.level<route.target)route.fill=fill;
        else if(Rules.supportsPlans(db)&&next.gains.length&&route.plan?.nextLevel===fill.level)opportunity=fill;
      }
    }
    const key=b.round&&seek?JSON.stringify([b.round,r.c.compId,b.lock,b.economy.level,seek.id,E.playable(r.c).map(h=>h.heroId).sort()]):'';
    const prior=key&&priorRoll?.key===key?priorRoll:null;
    const stop=prior&&(prior.done||seek.have>prior.have)?Math.max(prior.keep,b.economy.gold??0):prior?.keep;
    const pairReserve=!inactive&&!quest&&!transfer&&!sell&&!g&&!urgent.length&&!synergy?.goal&&!r.offer&&
      !route.levelReserve&&fieldPair(db,b,r,carry,seek);
    const baseline=transfer&&!transfer.remove&&!quest&&!r.offer&&!b.funds?.checking&&!((b.funds?.protect||0)>b.economy.gold)?
      {action:transfer.step,budget:transfer.reason,next:'上场后再核对羁绊和花费'}:
      operatingAdvice(b,route,b.tasks[carry.heroId],quest,seek,r.offer,stop,pairReserve);
    const tempo=comparePlans(b,route,baseline,opportunity,name);
    if(quest?.dynamic||quest?.recovery||quest?.remix&&(transfer||quest.met&&!quest.ready)){
      delete tempo.upgrade;delete tempo.roll;delete tempo.saving;
      Object.assign(tempo,{action:quest.step,budget:quest.detail,next:'换人或结算后重新核对'});
    }
    if(route.fill&&!tempo.unclear&&!tempo.bank&&!tempo.guarding&&!tempo.roll?.max&&!tempo.roll?.stopped)tempo.fill=route.fill;
    if(!inactive&&!transfer&&!quest&&!r.offer&&!route.funds?.checking&&!tempo.late&&!tempo.unclear)nextCheckpoint(b,tempo,route,name);
    if(inactive)delete tempo.roll;
    tempo.window=key&&tempo.roll?.max?{key,keep:tempo.roll.keep,have:seek.have}:
      prior&&tempo.roll?.stopped?{...prior,done:true}:prior;
    // A preview must never consume a burst. Its stop becomes active only
    // when this option is selected and validated for the current snapshot.
    if(key&&tempo.compare?.roll?.max)tempo.compare.window={key,keep:tempo.compare.roll.keep,have:seek.have};
    const timing={id:tempo.roll?.id||'',max:tempo.roll?.max||0,keep:tempo.roll?.keep||0,
      level:!inactive&&!tempo.purchase&&tempo.upgrade?.gap===0};
    if(tempo.roll?.pairReserve)timing.pair_reserve=tempo.roll.pairReserve;
    if(tempo.roll?.max||tempo.roll?.stopped||tempo.compare)
      money=withRollBudget(db,b,money,tempo);
    if(tempo.rush)timing.rush=true;
    if(tempo.stabilize)timing.stabilize=true;
    if(tempo.hold||tempo.bank)timing.hold=true;
    if(tempo.fill){
      timing.fill=tempo.fill.id;
      if(route.fillFormation)timing.fill_formation=route.fillFormation;
    }
    if(tempo.checkpoint)timing.checkpoint=tempo.checkpoint;
    if(tempo.roll?.max)tempo.focus='D '+tempo.roll.max+' 次内找'+name(tempo.roll.id)+'，'+tempo.roll.keep+' 金停';
    if(tempo.roll&&!tempo.roll.stopped&&!tempo.checkpoint)tempo.next=(tempo.roll.max?'找'+name(tempo.roll.id)+'，'+tempo.roll.stop:
      tempo.roll.threshold?'攒到 '+tempo.roll.threshold+' 金再找'+name(tempo.roll.id):tempo.roll.level+' 级再看'+name(tempo.roll.id)+'，按余额决定是否 D');
    if(tempo.fill&&!tempo.checkpoint&&!tempo.compare)tempo.next='升 '+tempo.fill.level+' 级后补'+name(tempo.fill.id)+'，'+tempo.fill.reason+'。'+tempo.next;
    tempo.why=[...modifiers(route.funds),
      tempo.guarding?tempo.budget:tempo.bank?'投资奖励按回合开始时的余额结算':
        route.funds?.protect&&Number.isInteger(b.economy.gold)&&route.funds.name+' 保留 '+route.funds.protect+' 金',
      info.summary,tempo.review,tempo.alternative].filter(Boolean).join(' · ');
    if(info.streak&&tempo.checkpoint&&!tempo.bank)tempo.action=T.streakLabel(info.streak)+' · '+tempo.action.replace('，先不 D','');
    if(!quest||quest.ready)route.next=tempo.action;
    const choice=b.choices.some(Boolean);
    const urgentNow=urgentTask&&!urgentTask.low&&mission;
    const immediate=choice?hex+(refresh!=null?' · 可刷第 '+(refresh+1)+' 格':''):
      b.draft?(draft.length?'优先 '+draft.join(' / '):'选秀 · 等待装备信息'):
      change||r.offer?.focus||sell||tempo.bank&&tempo.action||urgentNow||equip||tempo.focus||tempo.action;
    if(tempo.saving&&!inactive&&!quest&&immediate===tempo.action)timing.saving=tempo.saving;
    const card=route.plan?.byId.get(seek?.id);
    const adapt=route.plan?{target:route.target,focus:route.focus,seek:seek?.id||'',front:route.plan.front?.heroId||'',
      support:route.plan.support?.heroId||'',loss:route.plan.loss,gear:card?.items.slice(0,3)||[],
      seen:Math.round(card?.seen||0),contested:!!card?.contested}:undefined;
    const first=money.tracks[0];
    const aim=first?name(first.id)+(first.locked?' 待解锁':first.unknown?' 已见 '+first.have+' 张':' 还差 '+first.need+' 张'):'';
    const forecast=first?.calc?.finish==null?'':'按已知卡池和本轮预算模拟，搜齐'+name(first.id)+'约'+first.calc.finish+'%';
    const goal=tempo.compare&&tempo.fill?'升 '+tempo.fill.level+' 级后补'+name(tempo.fill.id)+'，'+tempo.fill.reason:
      route.focus?'目标 '+route.target+' 级追'+name(route.focus)+'三星':
      '目标 '+route.target+' 级，主力'+name(carry.heroId);
    const close=b.economy.level&&route.target<=b.economy.level+1;
    const memory=[change,tempo.action,tempo.why,!tempo.why.includes(tempo.budget)&&tempo.budget,tempo.next,close&&goal,...gear.assigned.map(u=>u.tip),sell,close&&aim,close&&forecast,mission,layout.side?layout.note:'',b.draft&&draft.length?'选秀 '+draft.slice(0,2).join(' 或 '):'']
      .filter(Boolean).join('。').slice(0,205);
    const play={move,gear,money,layout,refresh,transfer,timing,change,sell,equip,aim,mission,missionId:urgentTask?.id,immediate,memory,draft,transition,tempo,adapt};
    play.adjustment=quest?.remix||quest?.dynamic?quest.detail:explain(db,b,r,play,route);
    play.goal=quest?.remix||quest?.dynamic?(quest.ready?'先稳九人口，再看补位':'九级同场激活九个非单人羁绊'):goal;
    play.strategies=strategyKeys(b,r,play,quest&&!quest.ready||urgent.some(t=>t.id===carry.heroId),route);
    return play;
  }
  function explain(db,b,r,play,route){
    const {h,i}=index(db),a=play.adapt;
    if(!a||b.choices.some(Boolean)||b.draft)return '';
    if(play.tempo.compare)return play.tempo.why;
    if(play.tempo.bank||play.tempo.checkpoint&&play.tempo.why)return play.tempo.why;
    if(play.tempo.saving&&play.tempo.upgrade&&b.economy.xp){
      const {gold,xp}=b.economy;
      return '当前 '+gold+' 金，升 '+play.tempo.upgrade.level+' 级还差 '+(xp[1]-xp[0])+' 经验';
    }
    const lead=route.plan.lead.heroId,gate=b.tasks[lead];
    if(gate&&!gate.ready&&h[lead])return h[lead].name+(gate.conflict?'形态待核对，先保留过渡牌':gate.blocked?'形态互斥，保留过渡牌':'待解锁，先保留任务牌');
    const buy=r.offer?.budget&&r.offer.targets[0],id=buy?.heroId||a.seek;
    const card=route.plan.byId.get(id),who=h[id]?.name;
    const rival=route.plan.byId.get(lead),parts=[];
    if(buy)parts.push(buy.heroName+(buy.mergePending?'可合星':buy.merge?'可合'+buy.merge+'星':'本店可拿'));
    if(a.loss>=12)parts.push('上轮掉 '+a.loss+' 血');
    else if(b.economy.hp!=null&&b.economy.hp<=35&&(route.situation?.known||play.tempo.roll?.max)&&id===a.front)parts.push('剩 '+b.economy.hp+' 血，先补前排');
    if(who&&card){
      if(!buy&&E.hasMerge(card))parts.push(who+(card.mergePending?'差一张合星':'差一张合'+card.merge+'星'));
      if(!buy&&h[lead]&&rival?.contested&&id!==lead){
        const pressure=rival.seen>=1?'对手约有 '+Math.round(rival.seen)+' 张'+h[lead].name:h[lead].name+'有同行';
        parts.push(pressure+'，先补'+who);
      }else if(card.contested&&card.h.heroStarNum===3)parts.push(who+'有同行，先保两星');
      if(card.items.length&&i[card.items[0]])parts.push(i[card.items[0]].name+'适合'+who);
      if(!buy&&!E.hasMerge(card)&&card.copies>=4)parts.push(who+'已持有 '+card.copies+' 张');
      if(!parts.length&&play.tempo.roll?.max){
        const star=card.copies>=3?3:2;
        parts.push((id===a.front?'前排':id===lead?'主力':'优先补强')+who+'还差 '+((star===3?9:3)-card.copies)+' 张合'+star+'星');
      }
      if(!buy&&play.tempo.upgrade&&!parts.length)parts.push(play.tempo.budget);
    }
    return parts.slice(0,2).join('，');
  }
  // Only attach art to the current, verified action. Never extract a name
  // from arbitrary strategy text or fall back to the previously seen hero.
  function overlayFocus({b,r,play,quest,recruits},line){
    if(b.combat||b.rolling||!line)return {};
    if(quest&&line===quest.step)return quest.focus;
    if(line===r.offer?.focus)return {shopHero:r.offer.targets[0].heroId};
    const buy=recruits.find(h=>line==='拿下'+h.heroName+' · '+h.price+' 金'&&b.shop.includes(h.heroId));
    if(buy)return {shopHero:buy.heroId};
    if(line===play.change)return {portrait:play.transfer?.add};
    if(line===play.tempo?.focus)return {portrait:play.tempo.roll.id};
    if(line===play.sell)return {portrait:play.move.sale?.id};
    if(line===play.equip)return {portrait:play.gear.assigned[0]?.receiver};
    if(line===play.mission)return {portrait:play.missionId};
    return {};
  }
  // Match only the canonical heading generated by the native action validator.
  // Free-form reasoning never supplies a hero, a cost or an item.
  function checkedRoll(db,b,roll,title){
    if(!roll?.max||!title)return;
    const name=index(db).h[roll.id]?.name;
    for(let n=1;n<=roll.max;n++){
      const keep=b.economy.gold-2*n;
      if(title==='最多 D '+n+' 次找'+name+' · '+keep+' 金停')return {...roll,max:n,keep};
    }
  }
  // Only surface concrete results from this request. A simulated purchase is
  // neither a recommendation nor a newly held piece. Recheck the live price.
  function reviewProgress(db,{b,r,route,play},event){
    const d=event.details||{},gold=b.economy.gold;
    if(event.stage==='purchase'){
      const {h}=index(db);
      const ids=E.unique(b.shop.filter(id=>h[id]&&h[id].name===d.name));
      const id=ids.length===1&&ids[0];
      const cost=id&&h[id].price===d.cost&&E.shopCost(gold,d.cost,b.funds);
      if(cost&&d.left===cost.left&&d.interest===cost.after)
        return {phase:'已试算买牌预算',compare:'试买'+h[id].name+'花 '+d.cost+' 金，剩 '+d.left+' 金，预计 '+d.interest+' 金利息。'};
    }else if(event.stage==='tempo'){
      const {level,xp}=b.economy,{protect,cap}=b.funds,round=play.tempo.checkpoint?.round;
      if(protect&&Number.isInteger(gold)&&gold<protect)return {phase:'已核对投资预算',
        compare:'存到 '+protect+' 金，每回合可得 '+T.reward(protect,protect)+' 次永久刷新。'};
      const keep=protect&&d.keep===protect?'保留 '+protect+' 金，超出部分才可花。':'';
      const cost=T.levelCost(xp,b.funds),point=round&&d.next===round?round+' 前，':'';
      const interest=cash=>Math.floor(Math.min(cash,cap)/10);
      let compare=keep;
      if(cost!=null&&Number.isInteger(gold)&&level>0&&level<10&&!b.draft&&!b.combat&&!b.rolling){
        const hold=protect?'守住 '+protect+' 金':cap?'不花钱有 '+interest(gold)+' 金利息':'当前不计利息';
        const alternative=gold<cost+protect?'还差 '+(cost+protect-gold)+' 金':
          '会剩 '+(gold-cost)+' 金'+(cap?'，可得 '+interest(gold-cost)+' 金利息':'');
        compare=point+hold+'。按现有经验升 '+(level+1)+' 级'+alternative+'。';
      }
      return {phase:'已比较三种方案',compare};
    }else if(event.stage==='compared'){
      const same=d.name===r.c.name&&Number.isInteger(d.count)&&d.count>0;
      const matched=same&&d.matched>0&&d.matched===r.matched.length?'已持有 '+d.matched+' 名目标弈子':'';
      const reserve=Number.isInteger(d.reserve)&&d.reserve>0&&d.reserve===route.floor&&d.reserve<=gold?
        '按本轮预算留 '+d.reserve+' 金':'';
      const details=[matched,reserve].filter(Boolean).join('，');
      return {phase:'正在核对决策',compare:details&&details+'。'};
    }
  }
  // Reuse a local comparison only for the actual action. In particular a
  // shorter burst changes the gap, even when the card did not change.
  function samePace(db,{b,play},title){
    if(!title)return true;
    const t=play.tempo;
    if(title==='先留钱，不刷新')
      return !!(t.hold||t.saving||t.bank||t.checkpoint||t.guarding||t.compare?.chosen==='hold')&&!play.timing.level&&!t.roll?.max;
    if(play.timing.level&&t.upgrade)return title==='升到 '+t.upgrade.level+' 级 · 约 '+t.upgrade.cost+' 金';
    const checked=checkedRoll(db,b,t.roll,title);
    return !!checked&&checked.keep===t.roll.keep&&checked.max===t.roll.max;
  }
  // Each line answers a different question about the current, already
  // validated action. None of these strings can create an action or a mark.
  function brief(db,turn,view){
    const {b,r,route,play,quest,synergy,picks=[]}=turn,{h,i}=index(db);
    const {phase,reason,line,trial,hud,shopHero,title,progress,watchIds=[],missionId}=view;
    const {tempo,transfer,transition}=play,{level,gold,xp}=b.economy,funds=b.funds;
    const {pace,change}=hud||{},info=route.situation||{},card=id=>h[id]?.name;
    const words=ids=>ids.map(card).filter(Boolean).slice(0,2).join('、');
    const unique=(values,avoid)=>values.find(s=>typeof s==='string'&&s.trim()&&!avoid.includes(s))||'';
    const fit=(s,n)=>{
      if([...s].length<=n)return s;
      const part=[...s].slice(0,n-1).join(''),end=part.lastIndexOf('。');
      return end>=n/2?part.slice(0,end+1):part+'…';
    };
    // The timeline has the complete checked explanation. On the HUD, use
    // the board-specific reason if the same spend or stop already appears
    // in the price comparison or the next condition.
    const repeatedSpend=reason&&title&&(shopHero||pace?.kind==='roll')&&
      /[0-9０-９一二两三四五六七八九十百]+\s*(?:金|次|下)|[刷搜ＤｄDd]\s*到.{0,5}星/.test(reason);
    const finish=(why,compare,next)=>{
      const checked=(!repeatedSpend&&reason)||unique([why,tempo.budget,tempo.why],[line]);
      const extra=unique([progress?.compare,compare],[line,checked,next]);
      return {phase:fit(phase,14),scene:T.scene(b),why:fit(checked,130),compare:fit(extra,70),
        next:fit(unique([next],[line,checked,extra]),96)};
    };
    if(b.draft)return finish(play.gear.advice?.why||'暂时没有明确的散件缺口。',play.gear.advice?.compare,
      '选秀结束后，按实际拿到的装备和弈子安排分配。');
    if(view.choosing){
      const pick=picks.find(p=>title==='选第 '+(p.i+1)+' 项 · '+p.name)||picks[0];
      const alt=pick?.score&&picks.find(p=>p.i!==pick.i&&p.score>0&&p.why!==pick.why);
      const compare=alt?'第 '+(alt.i+1)+' 项'+alt.name+'，'+alt.why+'。':'';
      const invest=pick&&T.funds(db,{augments:[pick.id]}).protect;
      return finish(pick?.why||'等强化名称和位置读清再选。',compare,invest?
        '如果选了投资，确认图标后按 '+invest+' 金重算能花多少。':'选定后核对已选图标，再按新效果算买牌和升级费用。');
    }
    if(funds.checking)return finish('投资图标只读到一次，还不能确定已选强化。','',
      '下一帧再次读到相同图标，再核对保留金额。');
    if(b.rolling)return finish('商店正在换牌，旧卡位已失效。','','等五格稳定后，再按新来牌和余额算预算。');
    if(b.combat)return finish('战斗尚未结算，先看本轮掉血和连胜变化。','',
      '回到备战后，用结算血量和新商店判断是否需要补强。');
    const cash=Number.isInteger(gold),protect=funds.protect;
    const income=n=>Math.floor(Math.min(n,funds.cap)/10);
    const loss=amount=>income(gold)-income(gold-amount);
    const contested=route.plan?.byId.get(pace?.id||route.plan.lead?.heroId);
    const rivals=contested?.contested&&contested.seen>=1&&card(contested.id)?
      '侦察估计对手已持有约 '+Math.round(contested.seen)+' 张'+card(contested.id)+'。':'';
    const peers=rivals||(info.peers?'近期记录中约有 '+info.peers+' 家同行。':'');
    const stronger=info.behind?'侦察到的 '+info.boards+' 家里，有 '+info.behind+' 家人口或星级领先。':'';
    const danger=info.damage>0?'上轮掉了 '+info.damage+' 血。':info.low?
      (info.known?'血量偏低，优先稳住这轮。':'还没读清场上弈子，无法判断换谁。'):'';
    const pending=missionId&&synergy?.safe&&synergy.goal===missionId&&!synergy.partial&&!synergy.needLevel?synergy:null;
    const gap=pending&&Number.isInteger(pending.target)&&pending.target>0?
      (pending.panel!=null?'任务栏 ':'棋盘估计 ')+(pending.panel??pending.current)+'/'+pending.target+' '+pending.unit:'';
    const bench=(id,slot)=>card(id)&&b.pieces.some(p=>p[0]===id&&p[1]===slot&&trusted(p,b))?
      '备战席第 '+(slot+1)+' 格的'+card(id):'';
    if(trial)return finish(trial.why||pending?.hint||'任务条件还需要核实。',gap,trial.next);
    if(change&&transfer?.add===change.add){
      const on=bench(change.add,change.slot-1);
      const delta=transfer.delta||transfer.reason||'';
      const why=quest?.recovery?'已确认解锁，临时上场的牌可以换回了。':
        quest&&!quest.ready?transfer.detail:delta?.startsWith('开 ')?'上场可'+delta+'。':delta||transfer.detail;
      const proof=on&&on+'已到手'+(transfer.star?'，当前 '+transfer.star+' 星':'')+'。';
      const next=quest?.recovery?'换回后核对装备归属和羁绊，避免拆掉已成型的组合。':
        quest&&!quest.ready?quest.returnHint||'换后先核对任务栏，保留换下的牌，确认解锁再换回。':
        change.off?'先留住'+card(change.off)+'，等新阵容站稳再处理装备。':'补位后核对新羁绊和装备，再决定是否换人。';
      return finish(why,proof||gap,next);
    }
    const hold=title==='先留钱，不刷新';
    const allowed=r.offer?.budget&&(!turn.context||turn.context.buyable.includes(shopHero))&&
      (title?title==='拿下'+card(shopHero)+' · '+h[shopHero]?.price+' 金':r.offer.targets[0]?.heroId===shopHero);
    const selected=allowed&&b.shop.includes(shopHero)&&h[shopHero];
    const cost=selected&&E.shopCost(gold,selected.price,funds);
    if(selected&&cost&&!hold){
      const info=E.mergeInfo(b,shopHero),merge=info?.merge,best=quest?.completion===shopHero&&quest.projection?.best;
      const core=E.playable(r.c).find(t=>t.heroId===shopHero);
      const why=info?.mergePending?'已核对两张一星，还有弈子身份未确认，最终星级要等买后再看。':
        merge?'已核对持牌和星级，补这一张就能合 '+merge+' 星。':
        best?'本店这张能补任务缺口，买到后还得核对上场条件。':
        core&&E.core(core)?'本店已有主力，先留买牌钱，刷新会错过这张。':'这张能补当前阵容，先确认入手再考虑刷新。';
      const compare='买后剩 '+cost.left+' 金'+(protect?'，仍保留 '+protect+' 金。':
        funds.cap===0?'，本局不计利息。':cost.loss?'，本轮会少 '+cost.loss+' 金利息。':
          cost.after?'，仍有 '+cost.after+' 金利息。':'，不影响本轮利息。');
      const off=best?.complete&&best.affordable&&!best.adds.length&&best.remove.length===1&&card(best.remove[0]);
      const next=off?'买后核对备战席和星级，再试换下'+off+'，达标后等结算。':
        info?.mergePending?'先停搜，买后核对'+selected.name+'的最终星级。':
        merge?'买后核对'+selected.name+'是否已合 '+merge+' 星，合星后停搜。':
        best?'买后核对备战席，确认能上场再调整任务阵容。':
        '买后确认'+selected.name+'已到手，再用实际余额重算升级和刷新。';
      return finish(why,compare,next);
    }
    const outlook=turn.outlook;
    if(outlook&&pace&&!change&&!hud.gear?.length&&!trial&&!shopHero&&!missionId&&!view.manual&&
      !quest&&!turn.swap&&!tempo.unclear&&!tempo.late&&!b.rolling&&!b.combat&&
      samePace(db,turn,title)){
      const story=finish(outlook.why,outlook.compare,outlook.next);
      // A progress event cannot replace the measured price of the alternative.
      if(outlook.compare&&outlook.compare!==story.why)story.compare=fit(outlook.compare,70);
      if(outlook.insight)story.insight=outlook.insight;
      return story;
    }
    if(protect&&cash&&(gold<protect||tempo.guarding)){
      const count=T.reward(gold,protect),reward='回合开始时按余额结算，'+gold+' 金可得 '+count+' 次永久刷新。';
      const why=gold<protect?funds.name+'还差 '+(protect-gold)+' 金到上限。'+
        (count?reward:'回合开始时至少有 60 金，才有第一档永久刷新。'):tempo.budget;
      const compare=gold<protect?'存到 '+protect+' 金每回合可得 '+T.reward(protect,protect)+' 次'+
        (count?'，比现在多 '+(T.reward(protect,protect)-count)+' 次。':'。'):reward;
      const target=60+count*10;
      const next=(target<protect?'到 '+target+' 金时多得 1 次刷新。':'')+tempo.next;
      return finish(why,compare,gold<protect?next:tempo.next);
    }
    if(quest?.met&&!quest.ready||pending?.hold)return finish(quest?.detail||'进度已满足，还没有解锁确认。',gap,
      quest?.returnHint||'等结算确认解锁或看到目标来牌，再核对换回位置。');
    if(pending?.conflict)return finish(pending.hint,'','先核对场上星级和转职，等读数一致再换人。');
    if(quest&&!quest.ready||pending?.best&&line===play.mission){
      const best=quest?.projection?.best||pending?.best;
      const missing=best&&words(best.missing);
      const compare=gap&&best?gap+'，按方案上场预计到 '+Math.min(best.value,pending.target)+'。':gap;
      const next=quest?.returnHint||(best&&!best.fits?'先核对备战席空间和留牌，再考虑任务牌。':
        missing?'等'+missing+'到手再核对位置，先别拆阵。':
        quest?.dynamic?'场上和备战席读清后，再试算能补羁绊的换法。':tempo.next);
      return finish(quest?.detail||pending?.hint,compare,next);
    }
    if(turn.swap||title?.startsWith('考虑转向'))return finish(turn.swap?.reason,turn.swap?.detail||peers,
      '可在「本局助手」确认转阵。未确认前继续原阵。');
    const gear=play.gear.assigned[0];
    if(gear?.receiver&&line&&line===play.equip&&(gear.type==='craft'||
      hud?.gear?.some(x=>x.item===gear.equipId&&x.to===gear.receiver))){
      const owner=card(gear.heroId),holder=card(gear.receiver);
      const recipe=gear.recipe?.map(id=>i[id]?.name).filter(Boolean);
      const components=recipe?.length===2?'现有'+recipe.join('和')+'可合成这件装备。':'';
      const why=gear.temp?owner+'还没上场，'+holder+'能先用这件装备。':
        owner+'已在场，能直接用上这件装备。';
      const next=gear.temp?'等'+owner+'到场且能卸下装备，再从'+holder+'手里转交。':
        '换人前先核对'+owner+'的位置和装备，再决定是否交接。';
      return finish(why,components||stronger||danger,next);
    }
    if(pace?.kind==='roll'){
      const who=card(pace.id),merge=E.mergeStar(b,pace.id);
      const why=(danger||stronger)+(merge?who+'只差一张就能合 '+merge+' 星。':play.adjustment||'先找能立刻补强的目标牌。');
      const compare=stronger&&!why.includes(stronger)?stronger:peers||('这轮最多花 '+(gold-pace.keep)+' 金刷新'+
        (loss(gold-pace.keep)?'，会少 '+loss(gold-pace.keep)+' 金利息。':'，买牌钱已留出。'));
      return finish(why,compare,'见到'+who+'就停，没来牌也在 '+pace.keep+' 金停，不往下追。');
    }
    if(tempo.roll?.stopped)return finish('本轮停手线是 '+tempo.roll.keep+' 金。',
      gold>=2?'再 D 一次只剩 '+(gold-2)+' 金。':'当前余额不够付费刷新。',tempo.next);
    if(E.benchFull(b)&&!shopHero&&!r.offer?.budget)return finish('备战席已满，买新牌前要先确认能否合星。',
      peers||danger,'先核对装备和任务留牌，腾出空位再看商店。');
    if(r.offer&&!r.offer.budget&&!hold)return finish('本店有目标牌，当前还不能确认能买。',r.offer.detail,
      '等金币足够且目标仍在店里，再核对是否购买。');
    if(hold&&(tempo.purchase||tempo.roll?.max||tempo.rush||play.timing.level)){
      const offered=r.offer?.targets?.[0],buy=offered&&E.shopCost(gold,offered.price,funds);
      const compare=buy?'若拿'+offered.heroName+'会剩 '+buy.left+' 金'+(buy.loss?'，少 '+buy.loss+' 金利息。':'。'):
        peers||stronger||danger;
      return finish(tempo.why||'先保留本轮预算。',compare,play.timing.level?
        '等经验或备战席变化，再核对升 '+(level+1)+' 级能补谁。':
        '等来牌、余额或血量变化，再核对'+(offered?.heroName||card(tempo.roll?.id)||'主力')+'的预算。');
    }
    const up=tempo.upgrade,point=tempo.checkpoint,fill=tempo.fill;
    const supply=fill&&pace?.fill===fill.id&&bench(fill.id,fill.slot);
    const xpCost=T.levelCost(xp,funds);
    if(!level||!cash)return finish(!level?'等级没读清，无法核对棋盘容量。':'金币没读清，无法核对花费。',
      stronger||peers||danger,'等等级和金币读清后，再比较补人和留钱。');
    if(xpCost==null&&point)return finish('经验没读清，升级费用还不能确定。',stronger||peers||
      (supply&&supply+'可以补位。'),tempo.next);
    if(up&&up.level===level+1&&cash&&xpCost===up.cost){
      const needed='升 '+up.level+' 级还差 '+(xp[1]-xp[0])+' 经验';
      const left=gold-up.cost;
      const compare='现在升一级要 '+up.cost+' 金'+(left<0?'，还缺 '+(-left)+' 金。':'，升完剩 '+left+' 金'+
        (loss(up.cost)?'，少 '+loss(up.cost)+' 金利息。':'。'));
      const modifier=modifiers(funds).join('，');
      const due=tempo.review&&tempo.review.replace('复核 ','回看 ').replace(' 的计划 · ',' 的计划，')+'。';
      const basis=info.danger&&(danger||stronger)||due||peers||modifier&&modifier+'。';
      const why=tempo.rush&&supply?(basis||(info.tempo?'有机会保住连胜。':'这回合需要尽快补强。'))+supply+'上场可'+fill.reason+'。':
        info.losing&&funds.cap?(gold<10?'先攒到 10 金再吃第一档利息。':'暂缓升级可以保住利息。')+needed+'。':
        needed+'。'+(basis||(supply?supply+'能补位，'+fill.reason+'。':point?.mode==='check'?'还没有确认能补位的牌。':
          tempo.saving?'再存 '+(tempo.saving-gold)+' 金能多吃一档利息。':''));
      const next=point?tempo.next+(point.mode==='push'&&info.tempo?'。连胜断了再评估。':''):
        supply&&pace.now?'升到 '+up.level+' 级再上'+card(fill.id)+'。补位变化时先重新核对。':
        up.gap>0?'经验或金币变化时重算升级费用'+(fill&&bench(fill.id,fill.slot)?
          '，升到 '+up.level+' 级再看'+card(fill.id)+'能否补位':'')+'。':
        tempo.next;
      return finish(why,compare,next);
    }
    const pair=watchIds.find(id=>E.mergeInfo(b,id)&&h[id]);
    const held=pair&&card(pair)+'再来一张'+E.mergeLabel(E.mergeInfo(b,pair))+'。';
    const next=point||tempo.bank||tempo.hold&&!tempo.reservePair?tempo.next:held||tempo.next||
      (transition.find.length?'等'+words(transition.find)+'来牌后核对预算。':route.later);
    const why=unique([tempo.review,stronger,peers,danger,play.adjustment,tempo.budget,tempo.why],[line,next]);
    return finish(why,unique([stronger,peers,danger,held,tempo.budget],[line,why,next]),next);
  }
  function hudPlan(db,{b,r,play,quest,swap},title=''){
    if(b.combat||b.rolling||b.draft||b.choices.some(Boolean)||swap||title.startsWith('考虑转向'))return;
    const {h,i}=index(db),{tempo,transfer}=play;
    const held=(id,bench)=>b.pieces.filter(p=>p[0]===id&&(p[1]!=null)===bench);
    const known=(id,bench)=>{
      const same=held(id,bench);
      return h[id]&&same.length===1&&trusted(same[0],b)?same[0]:null;
    };
    const add=transfer&&known(transfer.add,true);
    const change=(!title||title===transfer?.step)&&add&&add[1]===transfer.slot&&(!transfer.remove||known(transfer.remove,false))?
      {add:transfer.add,off:transfer.remove||'',slot:add[1]+1}:null;
    if(!tempo.bank&&quest&&!quest.ready&&!change&&(!quest.remix||quest.met||!quest.early))return;
    const gear=[],stock=(b.items||[]).slice();
    for(const g of play.gear.assigned){
      // A recipe is useful advice, but only an observed item can be marked.
      const copy=stock.indexOf(g.equipId);
      if(g.type!=='owned'||copy<0)continue;
      if(!i[g.equipId]||!h[g.heroId]||g.receiver&&g.receiver===change?.off)continue;
      const to=g.receiver||g.heroId;
      if(g.receiver&&!known(to,false)&&to!==change?.add)continue;
      stock.splice(copy,1);
      gear.push({item:g.equipId,to,mode:!g.receiver?'save':g.temp?'loan':to===change?.add?'after':'give'});
    }
    const {upgrade:up,roll,fill}=tempo,{gold,level}=b.economy;
    let pace;
    if(!r.offer&&!tempo.purchase&&!b.shop.includes(roll?.id)&&Number.isInteger(gold)&&(level||tempo.bank)){
      const active=checkedRoll(db,b,roll,title);
      const allow=!title||title===transfer?.step;
      if(tempo.bank&&(allow||title==='先留钱，不刷新'))pace={kind:'bank',at:tempo.bank};
      else if(tempo.guarding&&up&&(allow||title==='先留钱，不刷新'))pace={kind:'level',level:up.level,at:up.threshold,now:false,fill:'',seek:'',when:0};
      else if(tempo.checkpoint&&!change&&(allow||title==='先留钱，不刷新')){
        const point=tempo.checkpoint;
        pace={kind:'plan',...point,fill:point.mode!=='wait'&&fill&&known(fill.id,true)?fill.id:''};
      }else if(tempo.saving){
        if(title==='先留钱，不刷新'||allow&&(play.immediate===tempo.action||change||gear.length))
          pace={kind:'save',level,at:tempo.saving};
      }else if(roll?.stopped&&(allow||title==='先留钱，不刷新')){
        // A confirmed stop stays actionable even when the model also says to save.
        pace={kind:'done',id:roll.id};
      }else if(title==='先留钱，不刷新'||tempo.hold)pace={kind:'hold'};
      else if(active||allow&&roll?.max){
        const {id,max,keep,star}=active||roll;
        if(h[id]&&gold-2*max===keep)pace={kind:'roll',id,max,keep,star,...(tempo.stabilize?{stabilize:true}:{}),
          ...(roll.pairReserve?{pairReserve:roll.pairReserve}:{})};
      }else if((allow||title==='升到 '+up?.level+' 级 · 约 '+up?.cost+' 金')&&up&&!up.afterBuy){
        const later=roll?.level===up.level&&h[roll.id]?roll:null;
        pace={kind:'level',level:up.level,at:up.threshold,now:!up.gap,...(tempo.rush?{rush:true}:{}),
          ...(quest?.remix&&quest.prepare&&level===8&&b.economy.hp>35&&!quest.ready?{remix:true}:{}),
          fill:fill&&known(fill.id,true)?fill.id:'',seek:later?.id||'',when:later?.level||0};
      }else if(allow&&roll?.threshold)pace={kind:'wait',at:roll.threshold,id:roll.id};
      else if(allow&&roll?.level===level+1)pace={kind:'later',level:roll.level,id:roll.id};
    }
    if(!change&&!gear.length&&!pace)return;
    return {change,gear,pace};
  }
  // Only game IDs and suggested cells go to the planner. Real pixel
  // anchors stay with the native renderer and are looked up at display time.
  function boardMarks(db,turn){
    const {b,play,r,quest,swap}=turn;
    if(!b.round||b.combat||b.rolling||b.draft||swap||turn.context?.plans||turn.context?.timing?.pair_reserve)return [];
    if(b.choices.some(Boolean)){
      if(b.choices.length!==3||quest?.recovery)return [];
      // Match original slots. Missing middle art never moves card three to slot two.
      const names=b.choices.map(id=>typeof id==='string'&&/^\d{1,12}$/.test(id)?db.hex?.[id]:'');
      if(names.filter(Boolean).length<2)return [];
      return b.choices.flatMap((id,i)=>names[i]&&names.indexOf(names[i])===names.lastIndexOf(names[i])?
        [{kind:'augment',id,slot:i+1}]:[]);
    }
    const hud=hudPlan(db,turn);
    const unique=(id,bench)=>{
      const pieces=b.pieces.filter(p=>p[0]===id);
      return pieces.length===1&&(pieces[0][1]!=null)===bench&&trusted(pieces[0],b);
    };
    const marks=[];
    const move=hud?.change;
    if(move&&unique(move.add,true)&&(!move.off||unique(move.off,false)))
      marks.push({kind:'deploy',id:move.add,off:move.off});
    if(r.offer?.budget&&!quest?.transfer){
      const full=E.benchFull(b);
      for(const h of turn.recruits||r.offer.targets){
        const id=h.heroId;
        if(b.shop.includes(id)&&(!full||E.mergeInfo(b,id))&&E.shopCost(b.economy.gold,h.price,b.funds)&&
          turn.context?.buyable?.includes(id)&&(!quest||quest.ready||quest.recruit.includes(id)))marks.push({kind:'shop',id});
      }
    }
    if(quest&&(!quest.ready||quest.recovery))return marks;
    for(const g of hud?.gear||[]){
      if(['give','loan'].includes(g.mode)&&unique(g.to,false)&&
        !marks.some(m=>m.kind==='equip'&&m.id===g.to&&m.item===g.item))
        marks.push({kind:'equip',id:g.to,item:g.item});
    }
    if(!move&&!play.transfer&&!r.offer?.budget&&!quest){
      const keeps=(play.move?.bench||[]).filter(x=>x.flag==='保留'&&x.id&&unique(x.id,true)&&
        Number.isInteger(x.slot)&&x.slot>=0&&x.slot<9&&b.pieces.some(p=>p[0]===x.id&&p[1]===x.slot));
      for(const x of keeps.slice(0,3))marks.push({kind:'bench',id:x.id});
    }
    for(const id of E.unique([...E.playable(r.c).map(h=>h.heroId),...(turn.review?.personal?turn.review.ids:[])])){
      if(!unique(id,false)||id===move?.off)continue;
      const p=play.layout.positions.find(p=>p.id===id);
      // A manually created lineup may have no reference cell at all.
      marks.push({kind:'position',id,row:p?.row||0,col:p?.col||0});
    }
    return marks.slice(0,16);
  }
  function occupiedCells(b){
    // Estimate only when the feet of a field piece land near a unique
    // cell centre. An unidentified piece also makes a cell unsafe to mark.
    const cells=[];
    for(const [,slot,,x,y] of b.pieces){
      if(slot!=null||!Number.isFinite(x)||!Number.isFinite(y))continue;
      const row=Math.round((y+109-361)/65);
      const step=57+2*row,offset=row%2?-14:14;
      const col=4+Math.round((x-500-offset)/step);
      if(row<1||row>4||col<1||col>7||Math.abs(x-500-offset-(col-4)*step)>24||
        Math.abs(y+109-361-row*65)>24||cells.some(([r,c])=>r===row&&c===col))continue;
      cells.push([row,col]);
    }
    return cells;
  }
  // A forecast never grants a landing cell. Rebuild only from a new, open
  // board and the exact slot used in its already checked change action.
  function deployCell(b,play,hud){
    const c=hud?.change,t=play.transfer;
    if(!c||c.off||!t||t.remove||c.add!==t.add||c.slot!==t.slot+1||b.combat||b.draft||b.rolling||
      b.choices?.some(Boolean)||b.economy.levelHeld||b.economy.timer!=null&&b.economy.timer<2)return;
    const field=b.pieces.filter(p=>p[1]==null),used=occupiedCells(b);
    if(!field.length||!(field.length<b.economy.level)||used.length!==field.length||!field.every(p=>trusted(p,b)))return;
    const same=b.pieces.filter(p=>p[0]===c.add);
    if(same.length!==1||same[0][1]!==t.slot||!trusted(same[0],b)||same[0][2]!==t.star)return;
    const cell=play.layout.positions.find(p=>p.id===c.add);
    if(!cell||used.some(([row,col])=>cell.row===row&&cell.col===col))return;
    return {id:c.add,slot:c.slot,star:t.star,row:cell.row,col:cell.col};
  }
  function checkedMark(db,turn,mark,options){
    if(!mark)return;
    const marks=options||boardMarks(db,turn);
    const option=marks.find(m=>m.id===mark.id&&m.kind===mark.kind);
    if(!option||Object.keys(mark).some(k=>!Object.hasOwn(option,k)))return;
    if(mark.kind==='shop'||mark.kind==='bench')return option;
    if(mark.kind==='augment')return mark.slot===option.slot?option:undefined;
    if(mark.kind==='deploy')return option.off===mark.off?option:undefined;
    if(mark.kind==='equip')return marks.find(m=>m.kind==='equip'&&m.id===mark.id&&m.item===mark.item);
    if(mark.kind!=='position')return;
    const {row,col}=mark;
    if(!Number.isInteger(row)||!Number.isInteger(col)||row<1||row>4||col<1||col>7||
      option.row&&option.row!==row||occupiedCells(turn.b).some(([r,c])=>r===row&&c===col)||
      turn.play.layout.positions.some(p=>p.id!==mark.id&&p.row===row&&p.col===col))return;
    return {...option,row,col};
  }
  const api={samePace,reviewSignal,reviewSchedule,reviewDelay,boardMarks,occupiedCells,deployCell,checkedMark,plan,planChoices,selectPlan,hudPlan,checkedRoll,operatingAdvice,levelBudget,transitionPlan,reviewKey,overlayFocus,odds,finishChance,scout,reroll,chase,positioning,equipment,swaps,brief,reviewProgress};
  if(typeof module==='object'&&module.exports)module.exports=api;else root.Playbook=api;
})(globalThis);

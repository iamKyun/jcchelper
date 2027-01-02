'use strict';
// The transcript stays in the main window. It is never sent back to the model.
const Timeline=(()=>{
  const byId=id=>document.getElementById(id);
  const log=byId('railLog'),latest=byId('railLatest'),empty=byId('railEmpty');
  const progress=byId('railProgress'),activity=byId('railActivity'),badge=byId('railState');
  const vitals=byId('railVitals'),meter=byId('callCount'),steps=[...progress.querySelectorAll('li')];
  let current=null,signature='',groupKey='',previous=null,follow=true,kind='',lastLiveRound='';
  function node(tag,cls,text){
    const el=document.createElement(tag);
    el.className=cls;
    if(text!=null)el.textContent=text;
    return el;
  }
  // Visible icons share the same descriptions with hover and keyboard focus.
  function stat(glyph,value,tip,cls=''){
    const el=node('span','railStat '+cls);
    el.innerHTML=icon(glyph);
    if(value!=='')el.append(document.createTextNode(value));
    el.dataset.tip=tip;
    el.setAttribute('role','img');
    el.setAttribute('aria-label',tip);
    el.tabIndex=0;
    return el;
  }
  function face(id,tip,cls=''){
    const h=heroes[id],el=node('button','heroHit planFace '+cls);
    el.dataset.do='hero';el.dataset.id=id;
    el.dataset.fallback=short(h.name);
    el.style.setProperty('--costColor',accent[h.price]||'var(--edge)');
    el.setAttribute('aria-label',[h.name,tip,'查看出装'].filter(Boolean).join(' · '));
    el.innerHTML=image('h',id);
    return el;
  }
  function mark(button,glyph,cls,text=''){
    const badge=node('i','faceMark '+cls);
    badge.setAttribute('aria-hidden','true');
    badge.innerHTML=icon(glyph);
    if(text)badge.prepend(document.createTextNode(text));
    button.append(badge);
  }
  function itemIcon(id,tip){
    const label=items[id]?.name||'装备',el=node('span','itemIcon');
    el.dataset.id=id;el.dataset.tip=label+(tip?' · '+tip:'');el.dataset.fallback=label;
    el.setAttribute('role','img');el.setAttribute('aria-label',el.dataset.tip);el.tabIndex=0;
    el.innerHTML=image('i',id);
    return el;
  }
  function connector(glyph='arrow'){
    const el=node('span','stepArrow');
    el.innerHTML=icon(glyph);el.setAttribute('aria-hidden','true');
    return el;
  }
  // Match and the coach rail render exactly the same checked assignments.
  function tactics(play){
    const box=node('div','tactics'),t=play.transfer;
    if(t||play.tempo.fill){
      const {id,level,slot}=play.tempo.fill||{};
      const row=node('div','changeStep'),incoming=t?.add||id;
      if(t?.remove){
        const off=face(t.remove,'下场 · '+t.offStar+' 星 · 换下后留在备战席','outgoing');
        mark(off,'minus','minus');
        row.append(stat('swap','换人',t.step+' · '+t.detail),off,connector());
      }else if(t)row.append(stat('plus','空位',t.step+' · '+t.detail));
      else row.append(stat('level',level+' 级补','升到 '+level+' 级后再上场'));
      const pos=t?.slot??slot,bench=Number.isInteger(pos)?'备战席第 '+(pos+1)+' 格':'备战席';
      const on=face(incoming,[t?'上场':'升级后上场',t?.star&&t.star+' 星',bench].filter(Boolean).join(' · '),'incoming');
      mark(on,'plus','plus');row.append(on);
      if(Number.isInteger(pos))row.append(stat('board',pos+1,bench,'benchSlot'));
      if(t?.gain?.length)row.append(node('small','stepWhy','+'+t.gain.join('、')));
      else if(t?.reason?.startsWith('开 '))row.append(node('small','stepWhy',t.reason));
      box.append(row);
    }
    for(const g of play.gear.assigned){
      const row=node('div','gearStep');
      row.append(stat('gear',g.type==='craft'?'先合成':g.mode,g.tip));
      if(g.recipe)row.append(itemIcon(g.recipe[0],'合成散件'),connector('plus'),itemIcon(g.recipe[1],'合成散件'),connector());
      const finished=itemIcon(g.equipId,g.mode);
      finished.classList.add('completed');
      row.append(finished,connector());
      if(g.temp)row.append(face(g.temp,'代拿 · '+g.tip,'holder'),connector());
      row.append(face(g.heroId,g.tip,'recipient'));
      box.append(row);
    }
    return box;
  }
  function rollRow(tempo){
    const {id,max,keep,stop,threshold,level}=tempo.roll;
    const row=node('div','rollStep');
    const label=tempo.roll.stopped?'这轮停 D':max?'最多 D '+max+' 次':threshold?'攒到 '+threshold+' 金再 D':level+' 级再看';
    row.append(stat('refresh',label,tempo.action+' · '+tempo.budget),
      face(id,tempo.roll.stopped?'本轮到此停手':max?'刷新目标 · '+stop:'到条件后再找'));
    if(max){
      const cue=tempo.roll.star?stat('star',tempo.roll.star+' 星停','合成 '+tempo.roll.star+' 星后停手','stopStar'):node('small','stepWhy',stop);
      row.append(stat('coins',keep,'到 '+keep+' 金停，已留买牌钱','rollKeep'),node('small','stepWhy','或'),cue);
    }
    return row;
  }
  function upgradeBudget(up,name){
    const {level,cost,floor,gap,left}=up,row=node('div','upgradeBudget');
    const plan=(name?'单买'+name+'后，':'')+'升 '+level+' 级约 '+cost+' 金，留 '+floor+' 金';
    if(name)row.append(node('small','','买后'));
    row.append(stat('level',level,plan),stat('coins',cost,'升级费用约 '+cost+' 金'),
      stat('shield',floor,'保留 '+floor+' 金'),
      stat(gap?'wait':'check',gap?'差 '+gap:'余 '+left,plan+(gap?'还差 '+gap+' 金':'，升级后剩 '+left+' 金'),gap?'shortfall':'enough'));
    return row;
  }
  function shopCards(offer,gold,funds){
    const row=node('div','shopTargets'+(offer.targets.length===3?' trio':''));
    for(const h of offer.targets){
      const budget=E.shopCost(gold,h.price,funds);
      const chip=node('div','shopTarget');
      if(budget&&!row.childElementCount)chip.classList.add('projected');
      chip.dataset.do='hero';chip.dataset.id=chip.dataset.unit=h.heroId;
      const why=budget&&E.mergeLabel(h)||h.role;
      const info=budget?'买后剩 '+budget.left+' 金，'+(budget.loss?'少 '+budget.loss+' 金利息':'利息不变'):offer.detail;
      const photo=face(h.heroId,[why,h.price+' 金',info].join(' · '));
      if(budget&&E.hasMerge(h))mark(photo,'star','merge',h.merge||'');
      const price=node('b','offerPrice');
      price.innerHTML=icon('coins');price.append(document.createTextNode(h.price??'–'));
      chip.append(photo,price);
      if(budget){
        const after=node('span','afterBuy'+(budget.loss?' lostInterest':''));
        after.append(document.createTextNode('→ '+budget.left));
        if(budget.loss){
          const loss=node('i','');
          loss.innerHTML=icon('chart');loss.append(document.createTextNode('−'+budget.loss));
          after.append(loss);
        }
        chip.append(after);
      }
      row.append(chip);
    }
    return row;
  }
  // Anchor only a visible history entry. The live / auto-follow path never
  // measures the list. Group synchronous tool events into one adjustment.
  let anchor=null,scrollFrame=0,bookmark=null;
  // A collapsed turn or a hidden pane can temporarily clamp scrollTop to
  // zero. Don't interpret that layout change as a user reading history.
  let openedFromEnd=null;
  function followEnd(){
    if(!follow||scrollFrame||log.hidden||byId('coachRail').hidden)return;
    scrollFrame=requestAnimationFrame(()=>{
      scrollFrame=0;
      if(follow&&log.clientHeight)jump();
    });
  }
  function readingPosition(){
    if(follow||!log.clientHeight)return null;
    const bounds=log.getBoundingClientRect();
    for(const row of log.children){
      if(row===current&&row.classList.contains('isCurrent'))continue;
      const {top,bottom}=row.getBoundingClientRect();
      if(top>=bounds.bottom)break;
      if(bottom<=bounds.top)continue;
      return {row,top};
    }
    return null;
  }
  function preserveHistory(){
    if(anchor)return;
    const reading=readingPosition();
    if(!reading)return;
    const {row,top}=reading;
    anchor=row;
    requestAnimationFrame(()=>{
      if(anchor!==row)return;
      anchor=null;
      if(!follow&&row.isConnected&&log.clientHeight){
        log.scrollTop+=row.getBoundingClientRect().top-top;
      }
    });
  }
  function setVisible(visible){
    const rail=byId('coachRail');
    if(rail.hidden===!visible)return;
    // The 20-turn history can lose its first entries while another tab is
    // open. Restore the actual entry being read, not the old scroll offset.
    if(!visible){
      bookmark=readingPosition();
      if(bookmark)bookmark.top-=log.getBoundingClientRect().top;
      anchor=null;
    }
    rail.hidden=!visible;
    if(visible&&bookmark){
      const {row,top}=bookmark;
      bookmark=null;
      if(!follow&&log.clientHeight){
        if(row.isConnected)log.scrollTop+=row.getBoundingClientRect().top-log.getBoundingClientRect().top-top;
        else log.scrollTop=0;
      }
    }
  }
  function jump(){
    anchor=null;
    log.scrollTop=log.scrollHeight;
    latest.hidden=true;
    follow=true;
  }
  latest.onclick=jump;
  // Expanding a past entry is a reading action even without a wheel event.
  log.addEventListener('click',ev=>{
    const stamp=ev.target.closest('.roundStamp');
    if(!stamp)return;
    const opening=!stamp.parentElement.open;
    if(opening){
      openedFromEnd=follow?stamp:null;
      follow=false;
    }else if(openedFromEnd===stamp){
      openedFromEnd=null;
      follow=true;
      followEnd();
    }
    requestAnimationFrame(()=>{
      if(!opening&&log.scrollHeight-log.scrollTop-log.clientHeight<24)follow=true;
      latest.hidden=follow||log.scrollHeight<=log.clientHeight;
    });
  });
  for(const event of ['wheel','pointerdown','keydown']){
    log.addEventListener(event,ev=>{
      if(ev.target.closest?.('.roundStamp'))return;
      openedFromEnd=null;
      if(scrollFrame){cancelAnimationFrame(scrollFrame);scrollFrame=0;}
    },{passive:true});
  }
  log.addEventListener('scroll',()=>{
    if(anchor||!log.clientHeight||follow&&scrollFrame)return;
    follow=log.scrollHeight-log.scrollTop-log.clientHeight<24;
    latest.hidden=follow;
  });
  function clear(resetSession=false){
    Motion.coach('idle');
    if(resetSession)lastLiveRound='';
    anchor=null;bookmark=null;openedFromEnd=null;current=null;signature='';groupKey='';previous=null;kind='';
    log.replaceChildren();log.hidden=true;
    latest.hidden=true;follow=true;progress.hidden=true;empty.hidden=false;
    meter.hidden=true;vitals.hidden=true;
  }
  function newGame(frame){
    const prior=Number(lastLiveRound.split('-')[0]);
    return prior>=2 && /^1-\d+$/.test(frame.round||'') ||
      prior>=4 && frame.round==='2-1' && frame.economy?.level!=null && frame.economy.level<=4;
  }
  function status(label,mode=''){
    badge.textContent=label;
    badge.dataset.mode=mode;
  }
  function showStep(done,text){
    if(activity.textContent!==text)preserveHistory();
    progress.hidden=false;
    progress.querySelector('ol').hidden=done<0;
    steps.forEach((el,i)=>{
      el.classList.toggle('done',i<done);
      el.classList.toggle('next',i===done);
      if(i===done)el.setAttribute('aria-current','step');else el.removeAttribute('aria-current');
    });
    activity.textContent=text;
    followEnd();
  }
  function usage(config,calls,info){
    meter.hidden=!config.enabled||!log.childElementCount||kind!=='live';
    const label=calls+' 次';
    if(meter.textContent!==label)meter.textContent=label;
    const tip='本局模型请求次数 · '+label+(config.name?'\n当前接口 · '+config.name:'')+(info?'\n'+info:'');
    if(meter.dataset.tip!==tip)meter.dataset.tip=tip;
  }
  function pinHint(){
    if(empty.hidden||!empty.hasAttribute("data-waiting"))return;
    const pinned=byId('hudEnabled').checked;
    byId('emptyHint').textContent=source==='paused'?'点上方「恢复」继续自动识别':
      !pinned?'点亮右上角图钉，在局内显示':live?'已置顶 · 进入己方棋盘后自动分析':'已置顶 · 游戏启动后自动识别';
  }
  function idle(mode,enabled){
    empty.removeAttribute('data-waiting');
    progress.hidden=true;
    const paused=mode==='paused',hold=mode==='hold';
    vitals.hidden=true;
    const showPast=kind==='live'&&log.childElementCount&&(paused||hold);
    if(!showPast&&log.childElementCount)clear();
    Motion.coach(paused?'paused':mismatch?'hold':TargetScan.pending?'scan':showPast?'hold':'idle');
    if(TargetScan.pending){
      status('识别阵容','on');
      if(showPast){archive();showStep(-1,TargetScan.hint);}
      else {
        empty.hidden=false;log.hidden=true;meter.hidden=true;
        byId('emptyTitle').textContent='等待游戏内阵容';
        byId('emptyHint').textContent=TargetScan.hint;
      }
      return;
    }
    if(live&&signal.startsWith('阵容详情 · ')){
      const team=Coach.current()?.b.lock&&Coach.current().r.c;
      const text=team?'已锁定 '+team.name:'返回棋盘后继续分析';
      status('阵容页');
      if(showPast){archive();showStep(-1,text);}
      else{
        empty.hidden=false;log.hidden=true;meter.hidden=true;
        byId('emptyTitle').textContent=team?'已锁定本局阵容':'正在查看阵容';
        byId('emptyHint').textContent=team?team.name:text;
      }
      return;
    }
    if(showPast){
      status(paused?'已暂停':'画面中断');
      archive();
      if(!enabled)meter.hidden=true;
      showStep(-1,paused?'识别已暂停，以下为本局记录。':'等待棋盘恢复，以下为上次读盘记录。');
      return;
    }
    empty.hidden=false;log.hidden=true;meter.hidden=true;
    if(mismatch){
      status('赛季不符');
      byId('emptyTitle').textContent='已暂停分析';
      byId('emptyHint').textContent='等待 S'+db.set+' 对局';
      return;
    }
    const waiting=live&&(!signal||signal.startsWith('等待金铲铲'));
    status(paused?'已暂停':live&&waiting?'自动识别':live?'等待棋盘':enabled?'待机':'本地建议',live?'on':'');
    byId('emptyTitle').textContent=paused?'识别已暂停':waiting?'等待金铲铲启动':live?'等待己方棋盘':'等待对局';
    empty.setAttribute('data-waiting','');
    pinHint();
  }
  function markShown(request){
    const row=current?.querySelector('.boardCue[data-request="'+request+'"] .markReceipt');
    if(row)row.textContent='浮层已显示';
  }
  function markerRow(m){
    const row=node('div','boardCue railEvidence');
    row.dataset.request=m.request;
    const place={shop:'商店',bench:'备战席',augment:'强化'}[m.kind]||'棋盘';
    row.append(stat('board','','AI '+place+'标记'),node('span','markReceipt',m.shown?'浮层已显示':'浮层建议'));
    if(m.kind==='augment'){
      row.append(node('span','','第 '+m.slot+' 项 · '+m.name));
      return row;
    }
    if(m.kind==='bench'){
      row.append(face(m.id,'留在备战席'),node('span','','备战席 '+m.slot+' · 保留'));
      return row;
    }
    if(m.kind==='shop'){
      row.append(face(m.id,'本店目标'),node('span','','本店优先'));
      if(m.after)row.append(node('span','','· 买后换下'),face(m.after,'买到后再换下，先留在备战席'));
      return row;
    }
    if(m.kind==='equip')row.append(itemIcon(m.item,'交给'),connector());
    if(m.kind==='deploy'&&m.off)row.append(face(m.off,'换下'),connector());
    row.append(face(m.id,m.kind==='deploy'?m.verb:m.kind==='equip'?'接收装备':'目标站位'));
    if(m.kind==='position')row.append(node('span','',m.row+' 排 '+m.col+' 列'));
    if(m.kind==='deploy')row.append(node('span','','备战席 '+m.slot+' · '+m.verb));
    return row;
  }
  function append(type,title,body='',hint='',marker){
    if(!current)return;
    const key=[type,title,body].join('\n');
    if([...current.querySelectorAll('.railMessage')].some(el=>el._key===key))return;
    preserveHistory();
    const message=node('div','railMessage '+type);
    message._key=key;
    const meta=node('div','messageMeta');
    const iconName={local:'scan',compare:'grid',purchase:'coins',ai:'spark'}[type];
    const symbol=node('span','messageSymbol');
    symbol.innerHTML=icon(iconName);
    const caption={local:'本地读盘',compare:'阵容对比',purchase:'预算试算',ai:'本回合建议'}[type];
    meta.append(symbol,node('span','',caption));
    if(hint)meta.append(node('small','',hint));
    message.append(meta,node('strong','',title));
    if(marker)message.append(markerRow(marker));
    if(body)message.append(node('p','',body));
    if(type==='ai'){
      // Match the Rust-validated action title only. The free-form explanation never selects a card.
      const target=previous.shop.map(id=>heroes[id]).find(h=>h&&title==='拿下'+h.name+' · '+h.price+' 金');
      const budget=target&&E.shopCost(previous.economy.gold,target.price,previous.funds);
      if(budget){
        const {gold,left,before,after,loss}=budget;
        const portrait=face(target.id,target.price+' 金','actionPortrait');
        message.prepend(portrait);
        const heading=message.querySelector('strong');
        heading.textContent='拿下'+target.name;
        heading.setAttribute('aria-label',title);
        const spend=node('div','spendSummary');
        spend.append(stat('coins',gold+' → '+left,'买后余额 '+gold+' → '+left+' 金'),
          stat('chart',before+' → '+after,'常规利息 '+before+' → '+after+' 金'+(loss?'，少 '+loss+' 金':'，不变'),loss?'lostInterest':''));
        message.append(spend);
        const price=node('small','actionPrice');
        price.innerHTML=icon('coins');price.append(document.createTextNode(target.price));
        meta.append(price);
      }
      for(const chip of current.querySelectorAll('.shopTarget')){
        chip.classList.remove('projected');
        chip.classList.toggle('recommended',chip.dataset.unit===target?.id);
      }
      // A validated model choice can differ from the local first option.
      // Reprice the upgrade against that card, or the wallet for a hold.
      const upgrade=current.querySelector('.upgradeBudget:not(.savings)');
      if(upgrade){
        const up=Playbook.levelBudget(previous.economy,current._levelRoute,budget);
        if(up)upgrade.replaceWith(upgradeBudget(up,budget?target.name:''));
      }
      const review=current.querySelector('.turnPlan .postPurchase');
      if(review){
        const next=budget?'买后核对持有和余额':'来牌或余额变化后复核';
        review.textContent=next;
        const note=current.querySelector('.turnPlan .purchaseNote');
        if(note&&(!budget||target.id!==note.dataset.id))note.hidden=true;
      }
      const step=current.querySelector('.railTask.tracked small');
      if(step)step.hidden=body.includes(step.textContent);
      current.querySelector('.ai')?.remove();
      current.append(message);
      if(follow){
        Motion.enter(message);
        Motion.advise();
      }
    }else{
      current.querySelector('.railEvidence').append(message);
    }
    if(!follow)latest.hidden=false;
    followEnd();
    return message;
  }
  function archive(){
    if(!current||!current.classList.contains('isCurrent'))return;
    preserveHistory();
    current.classList.remove('isCurrent');
    const summary=current.querySelector('.roundStamp');
    const takeaway=current.querySelector('.ai strong')?.textContent||current.dataset.recap||current.dataset.summary||current.querySelector('.local strong')?.textContent;
    let note=current.dataset.note;
    if(!takeaway&&note==='金币变化'&&previous?.economy.gold!=null){
      note='剩余 '+previous.economy.gold+' 金';
    }
    summary.querySelector('span').textContent=takeaway||note;
    current.open=false;
    followEnd();
  }
  function readings(b){
    const e=b.economy;
    vitals.hidden=false;
    for(const [id,value] of [['railRound',b.round||null],['railLevel',e.level],['railGold',e.gold],['railHp',e.hp]]){
      const el=byId(id),stat=el.parentElement;
      if(id==='railLevel')stat.title=e.levelHeld?'等级 · 本回合上次确认':'等级';
      el.textContent=value??'–';
      stat.setAttribute('aria-label',stat.title+' '+(value??'未知'));
    }
    byId('railHp').parentElement.classList.toggle('lowHp',e.hp!=null&&e.hp<=35);
  }
  function change(b,prev){
    if(!prev||prev.round!==b.round)return '备战';
    const differs=k=>b[k].join()!==prev[k].join();
    if(differs('choices')||differs('augments'))return '强化变化';
    if(differs('confirmed'))return '解锁变化';
    for(const [id,row] of Object.entries(b.readings)){
      const before=prev.readings[id];
      if(row.done&&!before?.done)return row.source==='panel'?'任务解锁':'来牌记录';
      if(!row.done&&!row.stale&&(row.current!==before?.current||row.total!==before?.total))return row.current===row.total?'等待结算':'解锁进度';
    }
    if(differs('units'))return '持有变化';
    if(differs('shop'))return '商店变化';
    if(prev.economy.level!==b.economy.level)return '等级变化';
    if(differs('items'))return '装备变化';
    if(prev.lock!==b.lock)return '目标变化';
    if(prev.economy.gold!==b.economy.gold)return '金币变化';
    return '局势更新';
  }
  function gamePlan(plan){
    const {b,play,primary,r}=plan,{tempo,transition:t}=play;
    const box=node('section','roundPlan');
    const steps=tactics(play);
    if(steps.childElementCount)box.append(steps);
    const note=(glyph,text)=>{
      const line=node('div','planNote');
      line.innerHTML=icon(glyph);line.append(node('span','',text));box.append(line);
    };
    if(plan.outlook)note('chart',plan.outlook.why);
    else if(tempo.why)note('chart',tempo.why);
    if(tempo.checkpoint)note('route',tempo.next);
    if(tempo.bank){
      const gold=b.economy.gold,at=tempo.bank;
      const row=node('div','upgradeBudget savings bank');
      row.append(stat('coins',gold+' → '+at,'投资奖励在回合开始时按余额结算'),
        stat('refresh',Tempo.reward(gold,at)+' → '+Tempo.reward(at,at)+' 次','回合开始可获得的永久刷新次数'),
        stat('wait','差 '+(at-gold),tempo.budget,'shortfall'));
      box.append(row);
      return box;
    }
    if(plan.quest?.dynamic||plan.quest?.remix&&(play.transfer||plan.quest.met&&!plan.quest.ready))return box;
    if(tempo.saving){
      const gold=b.economy.gold,at=tempo.saving;
      const row=node('div','upgradeBudget savings');
      row.append(stat('coins',gold+' → '+at,'下一档存钱目标 '+at+' 金'),
        stat('chart','利息 +1','按常规利息计算，到 '+at+' 金时多 1 金利息'),
        stat('wait','差 '+(at-gold),tempo.budget,'shortfall'));
      box.append(row);
    }else if(tempo.upgrade){
      current._levelRoute=plan.route;
      box.append(upgradeBudget(tempo.upgrade,tempo.purchase?r.offer.targets[0].heroName:''));
    }else if((!tempo.roll||!tempo.roll.max&&!tempo.roll.threshold&&!tempo.roll.stopped)&&!tempo.purchase&&tempo.budget!==r.offer?.detail){
      const line=node('div','planNote');
      line.innerHTML=icon('coins');
      line.append(node('span','',primary===tempo.action?tempo.budget:tempo.action+'。'+tempo.budget));
      box.append(line);
    }
    if(tempo.roll)box.append(rollRow(tempo));
    const targets=node('div','planLine');
    if(t.find.length){
      const seek=node('div','seekUnits');
      seek.append(stat('calibrate','优先','优先找牌，从左到右'));
      for(const id of t.find){
        const card=plan.recruits.find(h=>h.heroId===id);
        const photo=face(id,E.hasMerge(card)?'再拿一张'+E.mergeLabel(card):card?.role);
        if(E.hasMerge(card))mark(photo,'star','merge',card.merge||'');
        seek.append(photo);
      }
      targets.append(seek);
    }
    if(t.returnTo){
      const swap=node('div','returnUnits');
      swap.append(stat('swap',t.returnTo.cue,t.swap));
      for(const id of t.returnTo.ids){
        const locked=b.tasks[id]&&!b.tasks[id].ready;
        const photo=face(id,t.returnTo.when+'换回'+(locked?' · 待解锁':''));
        if(locked)mark(photo,'lock','locked');
        swap.append(photo);
      }
      targets.append(swap);
    }
    if(targets.childElementCount)box.append(targets);
    if(t.ids.length&&!plan.quest?.remix){
      const stage=node('div','stagePlan'),caption=node('div','stageCaption');
      const held=t.ids.length-t.missing.length,estimated=t.source==='本地推算';
      const title=b.economy.level+' 级'+(t.phase?' · '+t.phase:estimated?'留牌':'过渡');
      const subtitle=t.phase?(t.carry?'主 C · '+heroes[t.carry].name:'自定义站位'):t.source;
      caption.append(stat('board',title,title+' · '+t.source),node('small','',subtitle),
        stat('check',held+'/'+t.ids.length,'已持有 '+held+' 名，共 '+t.ids.length+' 名','haveCount'));
      const units=node('div','stageUnits');
      units.style.setProperty('--count',t.ids.length);
      for(const id of t.ids){
        const own=b.units.includes(id),seen=!own&&b.shop.includes(id);
        const unit=node('span','stageUnit'+(own?' held':seen?' offered':''));
        const photo=face(id,own?'已持有':seen?'商店来牌，未持有':'未见持有');
        if(own||seen)mark(photo,own?'check':'shop',own?'owned':'offered');
        unit.append(photo);units.append(unit);
      }
      stage.append(caption,units);box.append(stage);
    }
    if(t.phase&&t.note){
      const guide=node('details','turnPlan phasePlan'),label=node('summary','');
      label.innerHTML=icon('book');
      label.append(node('b','',t.phase+'运营'),node('span','',t.carry?'主 C · '+heroes[t.carry].name:'阵容参考'));
      guide.append(label,node('p','',t.note));
      box.append(guide);
    }
    if(t.swap&&!t.returnTo&&t.swap!==primary){
      const note=node('div','planNote');
      note.innerHTML=icon('swap');note.append(node('span','',t.swap));box.append(note);
    }
    return box;
  }
  function observe(plan,mode){
    const {b,r,primary,item,picks}=plan;
    if(mode!==kind)clear();
    readings(b);
    const replay=mode==='replay';
    const key=replay?JSON.stringify([b.round,b.combat,b.traits,b.units,b.pieces.map(p=>[p[0],p[1],p[2]]),b.choices]):plan.signature+JSON.stringify([b.events||[],plan.records.map(k=>k.id),plan.outlook,plan.primary,plan.swap?.signature]);
    if(key===signature&&current){
      if(!current.classList.contains('isCurrent')){
        Motion.coach('match');
        current.classList.add('isCurrent');current.open=true;followEnd();
      }
      return;
    }
    preserveHistory();
    Motion.coach('match');
    kind=mode;signature=key;
    empty.hidden=true;log.hidden=false;
    // Ordinary refreshes update the existing local plan. Rebuild its contents
    // so a budget change cannot inherit the old purchase, AI or tool evidence.
    const group=JSON.stringify([plan.reviewKey,[...plan.context.buyable].sort(),plan.context.events,b.draft]);
    const replace=mode==='live'&&current&&previous?.round===b.round&&
      (group===groupKey||change(b,previous)==='解锁变化');
    const planOpen=replace&&current.querySelector('.turnPlan')?.open;
    const rulesOpen=replace&&current.querySelector('.turnRules')?.open;
    const oldNote=replace&&current.dataset.note;
    if(replace)current.remove();
    else{
      archive();
      if(mode==='live'&&current&&b.round&&b.round===previous?.round){
        // A second plan supersedes this one. Keep its details for review
        // without repeating stale purchases or stop lines next to live tips.
        const note=change(b,previous);
        current.querySelector('.roundStamp span').textContent=note==='局势更新'?'此前的建议':note+'前的建议';
      }
    }
    groupKey=group;
    const round=b.round;
    const note=oldNote||((mode==='live'||replay)?change(b,previous):mode==='clipboard'?'剪贴板截图':'单帧识别');
    if(mode==='live'&&b.round)lastLiveRound=b.round;
    const facts=[b.economy.level!=null?b.economy.level+' 级':'',b.economy.gold!=null?b.economy.gold+' 金':'',
      b.economy.hp!=null?b.economy.hp+' 血':''].filter(Boolean);
    current=node('details','roundGroup isCurrent');
    current.dataset.note=note;
    current.dataset.comp=r.c.compId;
    current.open=true;
    const head=node('summary','roundStamp');
    head.append(node('b','',round||'本轮'),node('span','',note),node('i',''));
    head.title=facts.join(' · ');
    const evidence=node('div','railEvidence');
    const heading=node('div','railCaption',note==='备战'?'本轮分析':note);
    if(note==='备战')heading.classList.add('defaultCaption');
    if(facts.length)heading.append(node('small','pastFacts',facts.join(' · ')));
    evidence.append(heading);
    current.append(head,evidence);
    log.append(current);
    if(mode==='live'&&round&&previous?.round&&round!==previous.round&&follow){
      Motion.pulse(vitals.querySelector('.stagePill'));
    }
    while(log.children.length>20)log.firstElementChild.remove();
    if(replay){
      // Replay controls cover the shop and wallet. Only summarize visible evidence.
      previous=b;
      const traits=Object.entries(b.traits).map(([name,n])=>(n?n+' ':'')+name);
      const known=b.units.map(id=>short(heroes[id]?.name||'')).filter(Boolean);
      const pending=b.pieces.filter(p=>!p[0]).length;
      const pieces=[known.join('、'),pending?pending+' 处位置待核对':''].filter(Boolean);
      append('local',traits.join(' · ')||'回放棋盘',pieces.join(' · '));
      if(picks[0]?.score)append('compare','强化参考 · '+picks[0].name,picks[0].why);
      else if(!b.combat&&r.matched.length>=2)append('compare','阵容参考 · '+r.c.name,'已持有 '+r.matched.length+' 名阵容弈子');
      return;
    }
    if(plan.awaitingHex){
      previous=b;
      current.dataset.summary=plan.awaitingHex.title;
      append('local',plan.awaitingHex.title,plan.awaitingHex.detail);
      return;
    }
    const relevant=plan.task?.reading||r.matched.length||r.overlap.length||r.gears.length||r.common.length||b.lock||r.buying.length;
    const targets=r.offer?.targets||[];
    const moving=plan.quest?.path?.length&&plan.play.transfer;
    const visual=plan.play.transfer||plan.play.gear.assigned.length;
    const headline=plan.play.transfer&&primary===plan.play.change?
      (plan.play.gear.assigned.some(g=>g.receiver)?'先换人，再给装备':'调整上场阵容'):
      primary===plan.play.equip?'分配装备':primary===plan.play.tempo.focus?'本轮搜牌':primary;
    const title=b.draft?'选秀 · '+plan.play.draft.join(' / '):picks.length?primary:r.offer?r.offer.title:relevant?headline:
      b.shop.length?'已识别 '+b.shop.length+' 张商店牌':'已读取棋盘';
    const detail=b.draft?plan.play.gear.advice?.why||'暂时没有明确的散件缺口。':picks.length?picks[0].why:!relevant?'等待更多弈子或羁绊信息。':
      r.offer?r.offer.detail:moving?'':plan.quest?plan.quest.detail:!visual&&item&&item!==primary?item:'';
    current.dataset.summary=r.offer?.focus||(relevant?primary:title);
    if(note==='目标变化'||previous?.round===b.round&&previous.lock!==b.lock)
      current.dataset.recap=(b.lock?'已锁定 ':'推荐 ')+r.c.name;
    const freshEvents=replace||!previous||JSON.stringify(previous.events)!==JSON.stringify(b.events)||previous.round!==b.round;
    previous=b;
    const task=plan.task,tracked=task&&(task.fromPanel||task.reading?.fresh),tour=!tracked&&b.tours?.[0];
    const msg=append('local',title,detail);
    if(!targets.length&&!picks.length&&!b.draft)msg.classList.add('compactRead');
    if(relevant&&!picks.length&&!b.draft&&(task||tour)){
      const btn=node('div','railTask');
      btn.dataset.do=plan.outside?'hero':'detail';btn.dataset.id=plan.outside?task.id:r.c.compId;
      const source=tracked?(task.ready?'已解锁':task.reading.stale?'上次读数':'任务栏'):'';
      const heading=plan.quest?.panel&&tracked&&!task.ready?'史密奇 · '+plan.quest.phase+' · 任务栏':
        plan.quest?plan.quest.line:tour?tour.name:short(heroes[task.id].name)+' · '+(source||task.progress||task.label);
      if(tracked&&!targets.length){
        current.dataset.recap=plan.quest?.line||[heading,!task.ready&&task.progress,task.full&&!task.reading.stale&&task.label==='等结算'&&'等结算']
          .filter(Boolean).join(' · ');
      }
      const body=moving?(plan.quest.bridge?[moving.delta,'本步预计 '+Math.min(task.target,moving.count)+'/'+task.target+'，换后复核'].filter(Boolean).join(' · '):'换后复核星级和装备'):plan.quest?plan.quest.step:tour?tour.goal:tracked?(task.ready?task.next:task.note):task.next&&!task.next.startsWith('场上已识别')?task.next:
        task.blocked?'同名形态无法同时解锁':detail.startsWith(task.note)?'解锁后留 '+heroes[task.id].price+' 金等刷新':task.note;
      if(tracked&&!targets.length&&title===short(heroes[task.id].name)+' · '+task.label){
        msg.classList.add('taskOnly');
      }
      if(tour)btn.innerHTML=icon('spark');
      else {
        const photo=face(task.id,source||task.label);
        mark(photo,task.ready?'unlock':'lock',task.ready?'owned':'locked');
        btn.append(photo);
      }
      btn.classList.toggle('tracked',!!tracked);
      btn.classList.toggle('complete',!!task?.ready);
      const link=node('button','text');
      link.innerHTML=icon('arrow');
      link.setAttribute('aria-label',heading+(plan.outside?' · 查看弈子任务':' · 查看阵容任务'));
      const copy=node('span','');
      copy.append(node('b','',heading));
      if(tracked&&!task.ready){
        const meter=node('progress','');
        meter.max=task.target;meter.value=task.value;
        meter.setAttribute('aria-label',heading+' '+task.progress);
        const bar=node('span','taskMeter');
        bar.append(meter,node('span','',task.progress));copy.append(bar);
      }
      const showBody=body&&body!==title&&!title.endsWith(' · '+body);
      if(!tracked&&showBody&&!detail.startsWith(body))copy.append(node('small','',body));
      btn.append(copy,link);
      if(tracked&&showBody)btn.append(node('small','',body));
      msg.append(btn);
    }
    if(targets.length&&!picks.length&&!b.draft){
      const row=shopCards(r.offer,b.economy.gold,b.funds);
      const symbol=msg.querySelector('.messageSymbol');
      symbol.innerHTML=icon('shop');
      if(r.offer.budget){
        const hint=node('small','','单买 → 余额');
        hint.title='每张牌单独买一张，箭头后是剩余金币，下降数字为少收的利息';
        msg.querySelector('.messageMeta').append(hint);
        msg.querySelector(':scope>p')?.remove();
      }
      const label=msg.querySelector('strong');
      if(title===r.offer.title){
        msg.querySelector('.messageMeta span:nth-child(2)').textContent=title;
        label.replaceWith(row);
      }else label.after(row);
    }
    if(mode==='live'&&freshEvents&&b.events?.length){
      const changes=b.events.map(e=>({buy:'买入',sell:'疑似卖出',move:'换位',upgrade:'升至'+e.star+'星'})[e.kind]+' '+short(heroes[e.id]?.name||''));
      msg.append(node('small','trackNote',changes.join(' · ')));
    }
    if(relevant&&!picks.length&&!b.draft){
      const sy=plan.synergy;
      if(sy?.hint&&!moving&&(plan.quest?.dynamic&&targets.length||!plan.quest&&
          (sy.goal?sy.goal!==task?.id:sy.best.fit&&!plan.play.transfer&&sy.best.source<=1))){
        const cue=node('div','traitCue');
        cue.innerHTML=icon('layers');
        cue.append(node('span','',(sy.goal?short(heroes[sy.goal].name):'羁绊试算')+' · '+sy.hint));
        msg.append(cue);
      }
      const next=plan.play.sell;
      if(next&&next!==primary&&next!==detail)msg.append(node('small','trackNote',next));
      msg.append(gamePlan(plan));
      const {play}=plan;
      if(!r.offer&&primary){
        const selector=primary===play.change?'.changeStep .incoming':primary===play.equip?'.gearStep .planFace':
          primary===play.tempo.focus?'.rollStep .planFace':'';
        if(selector)msg.querySelector(selector)?.classList.add('actionTarget');
      }
      const route=node('details','turnPlan');
      route.open=!!planOpen;
      const line=node('summary','');
      const {tempo,transition}=plan.play;
      const cue=plan.outlook?.next||(tempo.purchase?'买后核对持有和余额':tempo.next);
      line.innerHTML=icon('route');
      line.append(node('b','',plan.outlook?'变数':'下轮'),node('span',tempo.purchase?'postPurchase':'',cue));
      route.append(line);
      if(plan.outlook?.compare)route.append(node('p','optionCost',plan.outlook.compare));
      if(cue!==tempo.next&&!plan.outlook){
        const note=node('p','',tempo.next);
        if(tempo.purchase){note.className='purchaseNote';note.dataset.id=r.offer.targets[0].heroId;}
        route.append(note);
      }
      const swap=plan.play.transfer;
      if(swap)route.append(node('p','',swap.step+' · '+swap.detail));
      for(const g of plan.play.gear.assigned)route.append(node('p','',g.tip));
      if(tempo.saving&&tempo.upgrade){
        const {level,cost,floor}=tempo.upgrade;
        route.append(node('p','','按当前经验升 '+level+' 级约 '+cost+' 金，另留 '+floor+' 金。经验变化后重算。'));
      }else if(tempo.roll||tempo.upgrade&&!tempo.purchase)route.append(node('p','',tempo.action+' · '+tempo.budget));
      if(play.goal&&!plan.quest)route.append(node('p','','成型计划 · '+play.goal));
      if(transition.find.length)route.append(node('p','','优先找 '+transition.find.map(id=>heroes[id].name).join('、')));
      if(transition.opening||transition.temporary)route.append(node('p','',transition.opening||transition.temporary));
      if(transition.returnTo)route.append(node('p','','换回 · '+transition.swap));
      route.append(node('p','','再下一轮 · '+plan.route.later));
      if(plan.play.preference)route.append(node('p','',plan.play.preference));
      if(r.contested.length)route.append(node('p','',plan.competition));
      const rules=plan.records.filter(k=>k.source==='教练策略');
      const guide=plan.records.find(k=>k.source==='运营参考');
      if(rules.length||play.adjustment||guide){
        const why=node('details','turnRules');
        const head=node('summary','');
        head.append(node('b','','依据'),node('span','',rules.map(k=>k.title.split(' · ')[0]).join(' · ')));
        why.open=!!rulesOpen;
        why.append(head,node('p','',plan.play.goal));
        if(play.adjustment)why.append(node('p','turnAdjustment',play.adjustment));
        if(guide)why.append(node('p','guideReason',guide.title+' · '+guide.date+'　'+guide.body));
        for(const k of rules)why.append(node('p','',k.body));
        route.append(why);
      }
      msg.append(route);
      if(plan.swap&&mode==='live'){
        const row=node('div','swapNote');
        row.append(node('strong','','考虑转 '+plan.swap.name),node('span','',plan.swap.reason+'。'+plan.swap.detail));
        msg.append(row);
      }
    }
    showStep(1,'已读到棋盘');
  }
  function stale(label='商店刷新'){
    Motion.coach('hold');
    archive();
    progress.hidden=true;
    status(label);
  }
  function local(label,text){
    Motion.coach('match');
    status(label);
    if(!current)return;
    progress.hidden=true;
    if(text){showStep(-1,text);}
  }
  function waiting(){
    local('等待复核','');
  }
  function begin(){
    Motion.coach('scan');
    status('分析中','on');
    if(current)showStep(1,'正在核对阵容与经济…');
  }
  function update(event){
    if(!current)return;
    const d=event.details;
    if(event.stage==='compared'){
      const pinned=previous?.lock&&Lineup.find(previous.lock);
      const comp=pinned||Lineup.find(d.compId);
      const traits=Object.entries(previous.traits).filter(([name,n])=>n>0&&comp?.traits.some(t=>t.name===name)).sort((a,b)=>b[1]-a[1]).slice(0,2).map(([name,n])=>n+' '+name);
      const evidence=[...traits,d.matched?'已持有 '+d.matched+' 名':'',d.contested?d.contested+' 家同行':''].filter(Boolean);
      const caption=pinned?'已锁定 '+pinned.name:d.count&&d.name?d.name:'暂无合适的阵容';
      const same=comp&&comp.compId===d.compId&&comp.name===d.name;
      const credit=same&&current.dataset.comp===d.compId?SeasonBook.guideCredit(db,comp,previous.round,d.guide):'';
      if(credit)evidence.push(credit);
      const message=append('compare',caption,same?evidence.join(' · '):'',same&&d.facts?d.facts+' 条参考资料':'');
      if(message&&same&&d.count){
        current.dataset.comp=comp.compId;
        const title=message.querySelector('strong');
        title.dataset.do='detail';title.dataset.id=comp.compId;title.tabIndex=0;
        title.insertAdjacentHTML('beforeend',icon('arrow'));
        title.setAttribute('aria-label','查看 '+comp.name+' 玩法');
        if(!pinned)Guide.recommend(comp.compId);
      }
      showStep(2,'正在生成并核对行动建议…');
    }else if(event.stage==='tempo'){
      showStep(2,'已比较存钱、升人口和小 D'+(d.keep?' · 保护 '+d.keep+' 金':d.next?' · '+d.next+' 复核':''));
    }else if(event.stage==='purchase'&&d.name){
      append('purchase','买入'+d.name+' 后剩 '+d.left+' 金','花费 '+d.cost+' 金，预计保留 '+d.interest+' 金利息。');
    }
  }
  function finish(text,ms,calls,marker,effort){
    if(!current||(current.querySelector('.ai')&&badge.dataset.mode==='done'))return;
    Motion.coach('match');
    const [title,...rest]=text.split('\n');
    status('已更新','done');
    showStep(3,'');
    progress.hidden=true;
    const usage=[effort,calls&&calls+' 次请求',ms&&(ms/1000).toFixed(1)+' 秒'].filter(Boolean);
    append('ai',title,rest.join('\n'),usage.join(' · '),marker);
  }
  function failure(reason){
    if(!current)return;
    Motion.coach('match');
    status('本地建议');
    showStep(-1,reason);
  }
  function resized(){
    followEnd();
  }
  window.addEventListener('resize',resized);
  new ResizeObserver(resized).observe(log);
  function invalidate(){
    if(kind==='live'&&current?.classList.contains('isCurrent'))signature='';
  }
  return {markShown,tactics,rollRow,pinHint,clear,stale,invalidate,newGame,hasSession:()=>kind==='live'&&!!current,idle,observe,local,waiting,begin,update,finish,failure,usage,resized,preserveHistory,setVisible};
})();

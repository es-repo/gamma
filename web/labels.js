const methodLabel=code=>({KO:'Нокаут',TKO:'Технический нокаут',SUB:'Сдача',DQ:'Дисквалификация',NC:'Бой не состоялся'}[code]||code);
function fitName(el,value){
 const width=el.parentElement.clientWidth;
 if(el.textContent===value&&el.dataset.width===String(width))return;
 el.textContent=value;
 el.dataset.width=width;
 el.style.fontSize='';
 el.style.overflowWrap='normal';
 let size=parseFloat(getComputedStyle(el).fontSize);
 const min=Math.min(size,document.body.classList.contains('operator')?20:26);
 while(size>min&&el.scrollWidth>el.clientWidth+1)el.style.fontSize=(size-=1)+'px';
 el.style.overflowWrap='';
}

// Both displays use the server clock, including for the ten-second threshold.
function clockState(b){
 if(b.result)return ['ready','Бой завершён'];
 if(b.running){
  if(b.ms<=10000)return ['warning','Последние секунды'];
  return b.resting?['break','Идёт перерыв']:['active','Идёт раунд'];
 }
 if(!b.ms)return ['warning',b.resting?'Перерыв окончен':'Приём оценок'];
 if(b.open&&!b.resting)return ['paused','Приём оценок'];
 const full=(b.extra?120:b.setup.seconds)*1000;
 if(!b.resting&&b.ms===full)return ['ready','Готов к старту'];
 return ['paused','Пауза'];
}
function updateClock(b){
 const [tone,label]=clockState(b);
 document.getElementById('clock').dataset.tone=tone;
 document.getElementById('mode').textContent=label;
}

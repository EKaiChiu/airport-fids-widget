import { BoardMode, FlightItem } from '../types/flight';

export function getLocalMockFlights(mode: BoardMode): FlightItem[] {
  if (mode === 'arrivals') {
    return [
      { time: '22:05', airline: '国泰', color: '#006564', flightNo: 'CX 501', dest: '东京成田', destEn: 'NRT', terminal: 'T1', gate: '--', status: 'arrived', statusText: '已到达', statusTextEn: 'ARRIVED' },
      { time: '22:15', airline: '国泰', color: '#006564', flightNo: 'CX 365', flightNos: ['CX 365', 'CA 6511'], dest: '上海浦东', destEn: 'PVG', terminal: 'T1', gate: '--', status: 'est', statusText: '预计 22:28', statusTextEn: 'Est at 22:28' },
      { time: '22:25', airline: '港航', color: '#d97706', flightNo: 'HX 607', dest: '首尔仁川', destEn: 'ICN', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
      { time: '22:40', airline: '快运', color: '#7c3aed', flightNo: 'UO 623', dest: '大阪关西', destEn: 'KIX', terminal: 'T2', gate: '--', status: 'delayed', statusText: '延误', statusTextEn: 'DELAYED' },
      { time: '22:55', airline: '国泰', color: '#006564', flightNo: 'CX 252', dest: '伦敦希思罗', destEn: 'LHR', terminal: 'T1', gate: '--', status: 'est', statusText: '预计 23:10', statusTextEn: 'Est at 23:10' },
      { time: '23:10', airline: '长荣', color: '#16a34a', flightNo: 'BR 855', dest: '台北桃园', destEn: 'TPE', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
      { time: '23:25', airline: '新航', color: '#0284c7', flightNo: 'SQ 894', dest: '新加坡', destEn: 'SIN', terminal: 'T1', gate: '--', status: 'cancelled', statusText: '取消', statusTextEn: 'CANCELLED' },
      { time: '23:40', airline: '国航', color: '#ef4444', flightNo: 'CA 109', dest: '北京首都', destEn: 'PEK', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
    ];
  }

  return [
    { time: '22:20', airline: '国泰', color: '#006564', flightNo: 'CX 673', flightNos: ['CX 673', 'QR 5820', 'AY 5102'], dest: '巴黎戴高乐', destEn: 'CDG', terminal: 'T1', gate: '--', status: 'boarding', statusText: '正在登机', statusTextEn: 'BOARDING' },
    { time: '22:30', airline: '国泰', color: '#006564', flightNo: 'CX 542', flightNos: ['CX 542', 'JL 7042'], dest: '东京羽田', destEn: 'HND', terminal: 'T1', gate: '--', status: 'est', statusText: '预计 22:45', statusTextEn: 'Est at 22:45' },
    { time: '22:45', airline: '港航', color: '#d97706', flightNo: 'HX 608', dest: '首尔仁川', destEn: 'ICN', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
    { time: '23:00', airline: '快运', color: '#7c3aed', flightNo: 'UO 622', dest: '台北桃园', destEn: 'TPE', terminal: 'T2', gate: '--', status: 'delayed', statusText: '延误', statusTextEn: 'DELAYED' },
    { time: '23:15', airline: '国泰', color: '#006564', flightNo: 'CX 368', flightNos: ['CX 368', 'CA 6512'], dest: '上海浦东', destEn: 'PVG', terminal: 'T1', gate: '--', status: 'est', statusText: '预计 23:30', statusTextEn: 'Est at 23:30' },
    { time: '23:25', airline: '国航', color: '#ef4444', flightNo: 'CA 110', dest: '北京首都', destEn: 'PEK', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
    { time: '23:40', airline: '日航', color: '#dc2626', flightNo: 'JL 026', dest: '大阪关西', destEn: 'KIX', terminal: 'T2', gate: '--', status: 'cancelled', statusText: '取消', statusTextEn: 'CANCELLED' },
    { time: '23:55', airline: '新航', color: '#0284c7', flightNo: 'SQ 895', dest: '新加坡', destEn: 'SIN', terminal: 'T1', gate: '--', status: 'scheduled', statusText: '准点', statusTextEn: 'ON TIME' },
  ];
}

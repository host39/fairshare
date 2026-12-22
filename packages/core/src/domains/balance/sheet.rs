use std::collections::{BTreeMap, HashMap};

use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::balance::ledger::{Debt, Entry, debts, nets, pairwise};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::DomainResult;
use crate::shared::money::Balances;

/// A group as balances see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GroupRef {
    pub id: Uuid,
    pub name: String,
    pub simplify: bool,
}

/// Reads expenses and payments that are not deleted.
#[async_trait]
pub trait LedgerRepository {
    /// The groups `person` belongs to, archived ones included.
    async fn ledger_groups(&mut self, person: Uuid) -> DomainResult<Vec<GroupRef>>;
    async fn group_entries(&mut self, groups: &[Uuid]) -> DomainResult<HashMap<Uuid, Vec<Entry>>>;
    /// The entries outside groups that `person` is part of.
    async fn direct_entries(&mut self, person: Uuid) -> DomainResult<Vec<Entry>>;
}

/// Everyone's balance in a group and the payments that settle it.
#[derive(Clone, Debug)]
pub struct GroupBalances {
    pub members: BTreeMap<Uuid, Balances>,
    pub debts: Vec<Debt>,
}

/// What someone owes one person, seen from that person: positive means they are owed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FriendBalances {
    pub total: Balances,
    pub groups: BTreeMap<Uuid, Balances>,
    pub direct: Balances,
}

/// All balances of one person.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub friends: BTreeMap<Uuid, FriendBalances>,
    pub groups: BTreeMap<Uuid, Balances>,
    pub names: HashMap<Uuid, String>,
}

/// A sheet in three sums per currency.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Totals {
    pub net: Balances,
    /// What others owe the person.
    pub owed: Balances,
    /// What the person owes others.
    pub owing: Balances,
}

impl Sheet {
    /// Puts one person's balances together from their groups and the entries outside groups.
    pub fn build(
        me: Uuid,
        groups: &[GroupRef],
        entries: &HashMap<Uuid, Vec<Entry>>,
        direct: &[Entry],
    ) -> Self {
        let mut sheet = Self::default();
        for group in groups {
            let entries = entries.get(&group.id).map_or(&[][..], Vec::as_slice);
            let mine = nets(entries).remove(&me).unwrap_or_default();
            sheet.groups.insert(group.id, mine);
            sheet.names.insert(group.id, group.name.clone());
            for debt in debts(entries, group.simplify) {
                sheet.collect(me, &debt, |friend| {
                    friend.groups.entry(group.id).or_default()
                });
            }
        }
        for debt in pairwise(direct) {
            sheet.collect(me, &debt, |friend| &mut friend.direct);
        }
        sheet
    }

    fn collect(
        &mut self,
        me: Uuid,
        debt: &Debt,
        part: impl FnOnce(&mut FriendBalances) -> &mut Balances,
    ) {
        let (other, amount) = if debt.to == me {
            (debt.from, debt.amount)
        } else if debt.from == me {
            (debt.to, -debt.amount)
        } else {
            return;
        };
        let friend = self.friends.entry(other).or_default();
        friend.total.add(&debt.currency, amount);
        part(friend).add(&debt.currency, amount);
    }

    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for friend in self.friends.values() {
            for (currency, amount) in friend.total.iter() {
                totals.net.add(currency, amount);
                if amount > 0 {
                    totals.owed.add(currency, amount);
                } else {
                    totals.owing.add(currency, -amount);
                }
            }
        }
        totals
    }
}

#[derive(Clone)]
pub struct BalanceService {
    runtime: Runtime,
}

impl BalanceService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    pub async fn totals(&self, me: Uuid) -> DomainResult<Totals> {
        Ok(sheet(&mut self.runtime.begin().await?, me).await?.totals())
    }
}

/// All balances of `me`.
pub async fn sheet(work: &mut Work, me: Uuid) -> DomainResult<Sheet> {
    let groups = work.db.ledger_groups(me).await?;
    let ids: Vec<Uuid> = groups.iter().map(|group| group.id).collect();
    let entries = work.db.group_entries(&ids).await?;
    let direct = work.db.direct_entries(me).await?;
    Ok(Sheet::build(me, &groups, &entries, &direct))
}

pub async fn group_balances(
    work: &mut Work,
    group: Uuid,
    simplify: bool,
) -> DomainResult<GroupBalances> {
    let entries = group_entries(work, group).await?;
    Ok(GroupBalances {
        members: nets(&entries),
        debts: debts(&entries, simplify),
    })
}

/// Whether `person`, or everyone when `None`, neither owes nor is owed anything in the group.
pub async fn is_settled(work: &mut Work, group: Uuid, person: Option<Uuid>) -> DomainResult<bool> {
    let nets = nets(&group_entries(work, group).await?);
    Ok(nets
        .iter()
        .filter(|(id, _)| person.is_none_or(|person| person == **id))
        .all(|(_, balances)| balances.is_settled()))
}

async fn group_entries(work: &mut Work, group: Uuid) -> DomainResult<Vec<Entry>> {
    let mut entries = work.db.group_entries(&[group]).await?;
    Ok(entries.remove(&group).unwrap_or_default())
}
